//! A resolved cite as grammar text: `[[key]]`, `[[key:TOKEN]]`, `[[repo/key]]`, `[[repo/key:TOKEN]]`.
//!
//! The old catalog resolves a cite to an artifact id or a `<slug>:<local>` entry id
//! (`resolve_cite_ref`). The committed markdown carries the same cite in the citation grammar,
//! on one `**Cites:**` line at the end of the entry's section. This module renders that text and
//! refuses a cite the grammar cannot name, so a cite is never written to the catalog while its
//! text twin is missing or wrong.

use crate::librarian::catalog::augmentation::PendingSection;
use crate::librarian::current_project::lookup_git_root;
use crate::librarian::derived::diff::{scope_of, Scope};
use crate::librarian::identity::gate::{check_tree, GateProblem};
use crate::librarian::identity::grammar::{parse_target, Reference};
use crate::librarian::identity::key::{key_of, Key, KeyError};
use crate::librarian::identity::key_space::{self, KEY_SPACE_FILE_REL};
use crate::librarian::identity::repo_name::{self, RepoName, REPO_FILE_REL};
use crate::librarian::tools::LibrarianRecoverableError;
use crate::librarian::util::{path_at_or_under_sql, root_and_prefix};
use anyhow::Result;
use rusqlite::OptionalExtension;
use std::collections::BTreeMap;
use std::path::Path;

/// The label of the line that holds an entry's citations.
pub(crate) const CITES_LABEL: &str = "**Cites:**";

/// The grammar text of a resolved cite: `[[key]]` for a document, `[[key:TOKEN]]` for an entry of
/// one, each prefixed `repo/` when the target lies in another repository.
///
/// `dst_ref` is what `resolve_cite_ref` returns: `<slug>:<local>` for an entry, else an artifact
/// id. The target's repository is the git root above its file. A cite is refused, with a text that
/// names the target by its file name and never by an absolute path, a row id or a 16-hex id, when
/// the target
///
/// - is not in the catalog, or lies in no git repository, or lies under a `.worktrees/<name>/`
///   directory that holds no `.git` (a linked worktree has a `.git` file, so it is its own git
///   root and is not refused);
/// - lies outside the key space, or has no valid key, or shares its key with another document of
///   its repository (judged by [`check_tree`] over the catalog's rows of that repository, so a
///   worktree shadow, a `//` spelling of one file and a row marked missing are not collisions);
/// - lies in another repository that has no committed name, so no `[[repo/key]]` form exists;
/// - yields text the grammar does not read as a file or an entry, such as a token with four
///   letters.
///
/// Two git roots are one repository when they are the same root, or a linked worktree and its
/// main checkout, or two linked worktrees of one main checkout, the main checkout being named by
/// an absolute pointer (see [`repository_root`]). Anything else is its own repository, a
/// submodule and a worktree with a relative pointer included; it falls to the committed-name
/// path, where equal committed names (another clone of it) make the roots one repository too. The
/// target's documents are then cited unqualified, whether or not either root has a committed
/// name.
///
/// `source_git_root` is the git root of the document that carries the cite: callers pass the git
/// root above that document's stored path. Roots are compared as paths by
/// component, so a trailing or doubled slash does not matter; only a symlinked spelling of one
/// root differs.
///
/// Accepted cost: the key check reads the catalog's rows, not the repository's commit tree. A
/// catalog row for a file the tree lacks (ignored build output, files of a nested repository) can
/// make a key look shared, so a cite can be refused for a collision the tree does not have.
/// A document the catalog has not indexed yet is not seen at all.
pub(crate) fn grammar_form_of(
    conn: &rusqlite::Connection,
    source_git_root: &Path,
    dst_ref: &str,
) -> Result<String> {
    let (abs_path, token) = target_of(conn, dst_ref)?;
    let name = file_name_of(&abs_path);
    let Some(target_root) = lookup_git_root(Path::new(&abs_path)) else {
        return Err(refused(format!(
            "`{name}` lies in no git repository, so it has no key to cite"
        )));
    };
    let rel = match scope_of(&target_root, &abs_path) {
        Scope::Inside(rel) => rel,
        Scope::Worktree => {
            return Err(refused(format!(
                "`{name}` is a copy under .worktrees/; cite the document in the main checkout"
            )))
        }
        Scope::OtherRoot => {
            return Err(refused(format!(
                "`{name}` cannot be named as a file of its repository"
            )))
        }
    };

    let space = key_space::load(&target_root).map_err(|e| unreadable(e, &target_root))?;
    if space.is_outside(&rel) {
        return Err(refused(format!(
            "`{name}` lies outside the key space ({KEY_SPACE_FILE_REL}), so it has no key to cite"
        )));
    }
    let committed = repo_name::read(&target_root).map_err(|e| unreadable(e, &target_root))?;
    let gate_name = match &committed {
        Some(name) => name.clone(),
        None => RepoName::parse("repo")?,
    };
    let population = population_of(conn, &target_root, &rel)?;
    for problem in check_tree(gate_name, &space, &population).problems {
        match &problem {
            GateProblem::InvalidKey(e) if invalid_rel(e) == rel => {
                return Err(refused(format!(
                    "`{name}` cannot be cited: {}",
                    problem.render()
                )));
            }
            GateProblem::DuplicateKey { rel_paths, .. } if rel_paths.contains(&rel) => {
                return Err(refused(format!(
                    "`{name}` cannot be cited: {}",
                    problem.render()
                )));
            }
            _ => {}
        }
    }
    let key = key_of(&rel).map_err(|_| {
        anyhow::anyhow!("internal: the key check passed a document that has no key")
    })?;

    let qualifier = if repository_root(&target_root) == repository_root(source_git_root) {
        None
    } else {
        let Some(target_name) = committed else {
            return Err(refused(format!(
                "`{name}` lies in another repository that has no committed name, so it cannot \
                 be cited as `[[repo/key]]`; commit {REPO_FILE_REL} there (name = \"...\")"
            )));
        };
        let source_name =
            repo_name::read(source_git_root).map_err(|e| unreadable(e, source_git_root))?;
        (source_name.as_ref() != Some(&target_name)).then_some(target_name)
    };

    let mut text = String::new();
    if let Some(qualifier) = &qualifier {
        text.push_str(qualifier.as_str());
        text.push('/');
    }
    text.push_str(key.as_str());
    if let Some(token) = token {
        text.push(':');
        text.push_str(token);
    }
    match parse_target(&text) {
        Reference::File { .. } | Reference::Entry { .. } => Ok(format!("[[{text}]]")),
        Reference::Bare { .. } | Reference::Malformed { .. } => Err(refused(match token {
            Some(token) => format!(
                "the entry id `{token}` is not in the citation grammar (one to three capital \
                 letters, a hyphen, digits), so `{name}` cannot be cited with it"
            ),
            None => format!("`{name}` has no citation form in the grammar"),
        })),
    }
}
/// The artifact id of the document a key names: the inverse of [`grammar_form_of`] for a whole
/// document (`[[key]]` or `[[repo/key]]`).
///
/// The population is the session's view of one repository, read from the old catalog's rows: the
/// rows under `main_root` (as [`population_of`] reads them) overlaid by the rows under
/// `worktree_root`, the linked worktree a session works in, keyed by repository-relative path.
/// For one path the worktree row wins, and a main row with its worktree twin is one document, not
/// a collision. The key space and the repository name are read from `worktree_root`, else from
/// `main_root`. Where one path has several rows (a `//` spelling beside the plain one) the plain
/// spelling is chosen, then the least id.
///
/// A reference is refused, with a text that names the scope (the catalog of this repository) and
/// never an absolute path, a row id or a 16-hex id, when
///
/// - it is qualified with a repository name other than this repository's committed name, because
///   across repositories a citation is report-only;
/// - no catalogued document of the repository has the key, or every document with that key lies
///   outside the key space (judged by [`check_tree`] over the same population);
/// - two or more documents of the repository share the key, so it cannot pick one;
/// - `key_use` is [`KeyUse::Write`] and the one row with the key has no file on disk: neither at
///   the row's own path nor at the same repository-relative path in the session's checkout
///   (`worktree_root`, where a worktree session's write to a main row lands). A file moved without
///   `doc(move)` before a reindex leaves such a row, and a write to it would reach a dead row
///   (bug 9cc05c1207754967). A read is not refused: it reports the missing file itself.
///
/// The three refusals that a new row can clear end in one remedy, `remedy`: [`document_id_of`]
/// passes [`REINDEX_AND_RETRY`], and a caller whose checkout keeps no rows passes the remedy that
/// needs no row (E6b-R25).
///
/// Only [`Reference::File`] is resolved here; another variant is an internal error, because the
/// caller filters them.
///
/// Its callers are the `doc` actions that take a key, not a cite, so a refusal here is plain
/// (see [`neutral_refusal`]): it never starts "cite refused:".
pub(crate) fn document_id_of_with_remedy(
    conn: &rusqlite::Connection,
    main_root: &Path,
    worktree_root: Option<&Path>,
    reference: &Reference,
    key_use: KeyUse,
    remedy: &str,
) -> Result<String> {
    let Reference::File { repo, key } = reference else {
        return Err(anyhow::anyhow!(
            "internal: a key is resolved only for a whole-document reference"
        ));
    };
    let repo_root = worktree_root.unwrap_or(main_root);
    let committed =
        repo_name::read(repo_root).map_err(|e| neutral_refusal(unreadable_text(e, repo_root)))?;
    if let Some(qualifier) = repo {
        if committed.as_ref() != Some(qualifier) {
            return Err(another_repository_refusal(qualifier, key));
        }
    }
    let space =
        key_space::load(repo_root).map_err(|e| neutral_refusal(unreadable_text(e, repo_root)))?;

    // path -> (id, the root the row lies under): the main rows, then the worktree rows over them.
    let mut view: BTreeMap<String, (String, &Path)> = BTreeMap::new();
    for root in std::iter::once(main_root).chain(worktree_root) {
        view.extend(
            chosen_rows_under(conn, root)?
                .into_iter()
                .map(|(rel, id)| (rel, (id, root))),
        );
    }

    let holders: Vec<&String> = view
        .keys()
        .filter(|rel| key_of(rel).is_ok_and(|k| k == *key))
        .collect();
    let (outside, inside): (Vec<&String>, Vec<&String>) =
        holders.into_iter().partition(|rel| space.is_outside(rel));

    let population: Vec<String> = view.keys().cloned().collect();
    let gate_name = match &committed {
        Some(name) => name.clone(),
        None => RepoName::parse("repo")?,
    };
    for problem in check_tree(gate_name, &space, &population).problems {
        if matches!(&problem, GateProblem::DuplicateKey { key: held, .. } if held == key) {
            return Err(neutral_refusal(format!(
                "the key `{key}` does not name one document: {}; name the one you mean by its \
                 16-hex id instead, and if one of these files was moved or deleted, \
                 {remedy}",
                problem.render()
            )));
        }
    }

    match inside.as_slice() {
        [rel] => {
            let (id, row_root) = view
                .get(*rel)
                .ok_or_else(|| anyhow::anyhow!("internal: a holder of the key has no row"))?;
            if key_use == KeyUse::Write
                && !is_on_disk(&row_root.join(rel))
                && !is_on_disk(&repo_root.join(rel))
            {
                return Err(neutral_refusal(format!(
                    "the key `{key}` names a catalogued document whose file {rel} is not on disk; \
                     if it was moved or deleted, {remedy}, or pass the 16-hex id of \
                     the document you mean"
                )));
            }
            Ok(id.clone())
        }
        [] if !outside.is_empty() => Err(outside_key_space_refusal(key)),
        [] => Err(neutral_refusal(format!(
            "no catalogued document of this repository has the key `{key}`; if the file exists, \
             {remedy}, or pass its 16-hex id"
        ))),
        _ => Err(anyhow::anyhow!(
            "internal: the key check passed a key held by several documents"
        )),
    }
}

/// [`document_id_of_with_remedy`] whose refusals that a new row can clear name
/// [`REINDEX_AND_RETRY`]: the remedy of a checkout whose old-catalog rows are kept.
pub(crate) fn document_id_of(
    conn: &rusqlite::Connection,
    main_root: &Path,
    worktree_root: Option<&Path>,
    reference: &Reference,
    key_use: KeyUse,
) -> Result<String> {
    document_id_of_with_remedy(
        conn,
        main_root,
        worktree_root,
        reference,
        key_use,
        REINDEX_AND_RETRY,
    )
}

/// Whether a key is resolved for a call that reads the document or one that writes it
/// ([`document_id_of`] refuses a write to a row whose file is gone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyUse {
    /// A read (`get`, `graph`, `state_at`, `event_list`, `gather`).
    Read,
    /// Every other action that takes a key.
    Write,
}

/// The remedy of the [`document_id_of`] refusals that a reindex can clear.
const REINDEX_AND_RETRY: &str = "run librarian(action=\"reindex\") and retry";

/// Whether a file is at `path`. A metadata error other than "not found" counts as present, so the
/// write guard of [`document_id_of`] refuses only a file it saw is missing.
fn is_on_disk(path: &Path) -> bool {
    path.try_exists().unwrap_or(true)
}

/// The refusal of `[[qualifier/key]]` where `qualifier` is not this repository's name: across
/// repositories a citation is report-only. The old catalog's resolver ([`document_id_of`]) and
/// the derived one (`doc_ref::resolve_for_read`) refuse with this one text.
pub(crate) fn another_repository_refusal(qualifier: &RepoName, key: &Key) -> anyhow::Error {
    neutral_refusal(format!(
        "`[[{qualifier}/{key}]]` names another repository; across repositories a citation is \
         report-only, so only a key of this repository can address a document here"
    ))
}

/// The old path's refusal of a key whose only holders lie outside the key space; the derived path
/// has its own text (`doc_ref::outside_key_space_where_instead`), because there a 16-hex id of the
/// file is refused too.
pub(crate) fn outside_key_space_refusal(key: &Key) -> anyhow::Error {
    neutral_refusal(format!(
        "the key `{key}` belongs to a document that lies outside the key space \
         ({KEY_SPACE_FILE_REL}), so it has no key; use its 16-hex id instead"
    ))
}

/// The old catalog's rows under `root` ([`rows_under`]), one per repository-relative path: where
/// a path has several rows (a `//` spelling beside the plain one) the plain spelling is chosen,
/// then the least id. [`document_id_of`] builds a session's view from it, and
/// `doc_ref::old_ids` the worktree rows of E4a-R8.
pub(crate) fn chosen_rows_under(
    conn: &rusqlite::Connection,
    root: &Path,
) -> Result<BTreeMap<String, String>> {
    let mut chosen: BTreeMap<String, (bool, String)> = BTreeMap::new();
    for found in rows_under(conn, root)? {
        let candidate = (!found.canonical, found.id);
        match chosen.get(&found.rel) {
            Some(best) if *best <= candidate => {}
            _ => {
                chosen.insert(found.rel, candidate);
            }
        }
    }
    Ok(chosen.into_iter().map(|(rel, (_, id))| (rel, id)).collect())
}

/// A refusal of a cite: an input-driven failure the caller can correct.
fn refused(message: String) -> anyhow::Error {
    LibrarianRecoverableError::new(format!("cite refused: {message}"))
}

/// A refusal for a configuration file of `root` that cannot be read: the lower layer's text with
/// the repository's path taken out.
fn unreadable(e: anyhow::Error, root: &Path) -> anyhow::Error {
    refused(unreadable_text(e, root))
}

/// The text of [`unreadable`], for a caller that words the refusal itself.
fn unreadable_text(e: anyhow::Error, root: &Path) -> String {
    let root = root.display().to_string();
    format!("{e:#}")
        .replace(&format!("{root}/"), "")
        .replace(&root, "the repository")
}

/// A refusal that is not about a cite: the same recoverable, input-driven error as [`refused`],
/// without its "cite refused:" lead. [`document_id_of`] answers the `doc` actions that take a
/// key, where that lead reads wrongly.
fn neutral_refusal(message: String) -> anyhow::Error {
    LibrarianRecoverableError::new(message)
}

fn file_name_of(abs_path: &str) -> String {
    Path::new(abs_path).file_name().map_or_else(
        || "the document".to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The main checkout a git root belongs to, for the comparison that decides whether two git roots
/// are one repository: the root itself, except for a linked worktree.
///
/// A linked worktree is a root whose `.git` is a pointer file naming `<main>/.git/worktrees/<name>`
/// (`is_linked_worktree` requires the `worktrees` component, so a submodule's `.git/modules/...`
/// pointer is not one). `lookup_git_root` stops at any `.git`, so a worktree session's git root is
/// the worktree while the catalog can hold the main checkout's row for the same document. The main
/// root is used only when it is absolute, holds a `.git` directory, and owns the git dir the
/// pointer names: that git dir sits directly in `<main>/.git/worktrees/`. A worktree of a
/// submodule has a pointer `<super>/.git/modules/<sub>/worktrees/<name>`, which cuts at the
/// superproject's `.git` but is not one of the superproject's worktrees. A relative pointer cannot
/// be told from another repository's (`../..` is the same text everywhere), and a pointer into a
/// directory that is no repository names nothing. In all these cases, and for a submodule, the
/// root is its own repository.
fn repository_root(git_root: &Path) -> std::path::PathBuf {
    use crate::util::path_security::{is_linked_worktree, worktree_main_root};

    if !is_linked_worktree(git_root) {
        return git_root.to_path_buf();
    }
    let Some(main) = worktree_main_root(git_root) else {
        return git_root.to_path_buf();
    };
    let owns_the_git_dir = main.is_absolute()
        && std::fs::symlink_metadata(main.join(".git")).is_ok_and(|meta| meta.file_type().is_dir())
        && pointed_git_dir(git_root)
            .is_some_and(|dir| dir.parent() == Some(main.join(".git").join("worktrees").as_path()));
    if owns_the_git_dir {
        main
    } else {
        git_root.to_path_buf()
    }
}

/// The git dir a root's `.git` pointer file names (`gitdir: <path>`), read through the bounded
/// pointer reader.
fn pointed_git_dir(git_root: &Path) -> Option<std::path::PathBuf> {
    let pointer = crate::util::fs::read_git_pointer(&git_root.join(".git"))?;
    pointer
        .lines()
        .find_map(|line| line.strip_prefix("gitdir:").map(str::trim))
        .map(std::path::PathBuf::from)
}

/// The path of the artifact `dst_ref` names, and the entry id when it names an entry.
fn target_of<'a>(
    conn: &rusqlite::Connection,
    dst_ref: &'a str,
) -> Result<(String, Option<&'a str>)> {
    let (column, value, token) = match dst_ref.split_once(':') {
        Some((slug, local)) => ("slug", slug, Some(local)),
        None => ("id", dst_ref, None),
    };
    let abs_path: Option<String> = conn
        .query_row(
            &format!("SELECT abs_path FROM artifact WHERE {column} = ?1"),
            [value],
            |r| r.get(0),
        )
        .optional()?;
    match abs_path {
        Some(abs_path) => Ok((abs_path, token)),
        None => Err(refused(
            "the cited document is not in the catalog".to_string(),
        )),
    }
}

/// The repository-relative paths of the documents the catalog holds under `target_root`, the
/// way the shadow diff reads them: a row marked missing, a `.worktrees/` copy and a path that is
/// not a plain path below the root are dropped, and `a//b` is `a/b`. `target_rel` is always in.
fn population_of(
    conn: &rusqlite::Connection,
    target_root: &Path,
    target_rel: &str,
) -> Result<Vec<String>> {
    let mut rels = vec![target_rel.to_string()];
    rels.extend(rows_under(conn, target_root)?.into_iter().map(|r| r.rel));
    Ok(rels)
}

/// One catalog row read for the population of a root.
struct RowUnder {
    /// The repository-relative path, `/`-separated.
    rel: String,
    /// The artifact id of the row.
    id: String,
    /// True when the row's stored path is spelled exactly `<root>/<rel>`, not `a//b` or `a/./b`.
    canonical: bool,
}

/// The rows the catalog holds under `root`, read the way the shadow diff reads them: a row marked
/// missing, a `.worktrees/` copy and a path that is not a plain path below the root are dropped,
/// and `a//b` is `a/b`.
fn rows_under(conn: &rusqlite::Connection, root: &Path) -> Result<Vec<RowUnder>> {
    let (root_text, prefix) = root_and_prefix(&root.to_string_lossy());
    let mut stmt = conn.prepare(&format!(
        "SELECT id, abs_path FROM artifact WHERE missing_since IS NULL AND {}",
        path_at_or_under_sql("abs_path", "?1", "?2")
    ))?;
    let rows = stmt.query_map(rusqlite::params![root_text, prefix], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut found = Vec::new();
    for row in rows {
        let (id, abs_path) = row?;
        if let Scope::Inside(rel) = scope_of(root, &abs_path) {
            let canonical = abs_path == format!("{}/{rel}", root.display());
            found.push(RowUnder { rel, id, canonical });
        }
    }
    Ok(found)
}

/// The path a key error was raised for.
fn invalid_rel(e: &KeyError) -> &str {
    match e {
        KeyError::NotMarkdown(path) => path,
        KeyError::NonCanonical { rel_path, .. } | KeyError::HexShaped { rel_path, .. } => rel_path,
    }
}

/// The one line that holds an entry's citations: `**Cites:** [[a]], [[b:F-3]]`, in input order,
/// an exact repeat dropped. No forms give an empty string: a label with nothing after it is not a
/// citation line.
pub(crate) fn cites_line(forms: &[String]) -> String {
    let mut seen = std::collections::HashSet::new();
    let kept: Vec<&str> = forms
        .iter()
        .map(String::as_str)
        .filter(|form| seen.insert(*form))
        .collect();
    if kept.is_empty() {
        String::new()
    } else {
        format!("{CITES_LABEL} {}", kept.join(", "))
    }
}

/// `section` with its citations as one labelled line at the end of its body, after a blank line;
/// a plain clone when there are none.
pub(crate) fn with_cites(section: &PendingSection, forms: &[String]) -> PendingSection {
    if forms.is_empty() {
        return section.clone();
    }
    PendingSection {
        body: format!("{}\n\n{}", section.body.trim_end(), cites_line(forms)),
        ..section.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{upsert as art_upsert, TestArtifactRowBuilder};
    use crate::librarian::catalog::Catalog;
    use std::path::{Path, PathBuf};

    /// A directory that is a git root (it holds `.git/`), under `base`.
    fn git_root(base: &Path, name: &str) -> PathBuf {
        let root = base.join(name);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        root
    }

    /// `.codescout/<file>` under `root` holding `text`.
    fn config(root: &Path, file: &str, text: &str) {
        let dir = root.join(".codescout");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
    }

    fn name_repo(root: &Path, name: &str) {
        config(root, "repo.toml", &format!("name = \"{name}\"\n"));
    }

    /// One artifact row at `abs_path`; `slug` is set when given.
    fn row(cat: &Catalog, id: &str, abs_path: &str, slug: Option<&str>) {
        art_upsert(
            cat,
            &TestArtifactRowBuilder::new(id)
                .with_abs_path(abs_path)
                .build(),
        )
        .unwrap();
        if let Some(slug) = slug {
            cat.conn
                .execute(
                    "UPDATE artifact SET slug = ?1 WHERE id = ?2",
                    rusqlite::params![slug, id],
                )
                .unwrap();
        }
    }

    fn at(root: &Path, rel: &str) -> String {
        format!("{}/{rel}", root.display())
    }

    fn refusal(r: anyhow::Result<String>) -> String {
        format!("{:#}", r.expect_err("the cite must be refused"))
    }

    #[test]
    fn a_file_ref_becomes_a_key_and_an_entry_ref_a_key_with_its_token() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(
            &cat,
            "id-target",
            &at(&root, "docs/target.md"),
            Some("target-slug"),
        );
        row(
            &cat,
            "id-area-readme",
            &at(&root, "docs/area/readme.md"),
            None,
        );

        assert_eq!(
            grammar_form_of(&cat.conn, &root, "id-target").unwrap(),
            "[[target]]"
        );
        assert_eq!(
            grammar_form_of(&cat.conn, &root, "target-slug:F-3").unwrap(),
            "[[target:F-3]]"
        );
        // A folder index is cited by its folder's name.
        assert_eq!(
            grammar_form_of(&cat.conn, &root, "id-area-readme").unwrap(),
            "[[area]]"
        );
    }

    #[test]
    fn a_non_canonical_target_name_is_refused_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-bad", &at(&root, "docs/Bad_Name.md"), None);

        let msg = refusal(grammar_form_of(&cat.conn, &root, "id-bad"));
        assert!(msg.contains("Bad_Name.md"), "{msg}");
        assert!(msg.contains("^[a-z0-9]+(-[a-z0-9]+)*$"), "{msg}");
        assert!(!msg.contains(&root.display().to_string()), "{msg}");
    }

    #[test]
    fn a_target_outside_the_key_space_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        config(&root, "key-space.toml", "exclude = [\"contrib/**\"]\n");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-x", &at(&root, "contrib/x.md"), None);

        let msg = refusal(grammar_form_of(&cat.conn, &root, "id-x"));
        assert!(
            msg.contains("x.md") && msg.contains("key-space.toml"),
            "{msg}"
        );
        assert!(!msg.contains(&root.display().to_string()), "{msg}");
    }

    #[test]
    fn a_shared_key_is_refused_naming_both_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-a-notes", &at(&root, "docs/a/notes.md"), None);
        row(&cat, "id-b-notes", &at(&root, "docs/b/notes.md"), None);

        let msg = format!(
            "{:#}",
            grammar_form_of(&cat.conn, &root, "id-a-notes").unwrap_err()
        );
        assert!(
            msg.contains("docs/a/notes.md") && msg.contains("docs/b/notes.md"),
            "{msg}"
        );
        assert!(!msg.contains(&root.display().to_string()), "{msg}");
    }

    #[test]
    fn worktree_shadows_and_double_slash_rows_are_not_collisions() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&root, "docs/t.md"), None);
        row(
            &cat,
            "id-shadow",
            &at(&root, ".worktrees/feat/docs/t.md"),
            None,
        );
        row(
            &cat,
            "id-slashes",
            &format!("{}//docs/t.md", root.display()),
            None,
        );
        row(&cat, "id-gone", &at(&root, "docs/old/t.md"), None);
        cat.conn
            .execute(
                "UPDATE artifact SET missing_since = 1 WHERE id = 'id-gone'",
                [],
            )
            .unwrap();

        assert_eq!(grammar_form_of(&cat.conn, &root, "id-t").unwrap(), "[[t]]");
    }

    #[test]
    fn a_foreign_target_is_qualified_by_its_committed_repo_name() {
        let tmp = tempfile::tempdir().unwrap();
        let mine = git_root(tmp.path(), "mine");
        let other = git_root(tmp.path(), "other");
        name_repo(&other, "other-repo");
        let cat = Catalog::open_in_memory().unwrap();
        row(
            &cat,
            "id-notes",
            &at(&other, "docs/notes.md"),
            Some("notes-slug"),
        );

        assert_eq!(
            grammar_form_of(&cat.conn, &mine, "id-notes").unwrap(),
            "[[other-repo/notes]]"
        );
        assert_eq!(
            grammar_form_of(&cat.conn, &mine, "notes-slug:F-3").unwrap(),
            "[[other-repo/notes:F-3]]"
        );
    }

    #[test]
    fn a_foreign_target_with_no_committed_name_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let mine = git_root(tmp.path(), "mine");
        let other = git_root(tmp.path(), "other");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-notes", &at(&other, "docs/notes.md"), None);

        let msg = refusal(grammar_form_of(&cat.conn, &mine, "id-notes"));
        assert!(msg.contains("repo.toml"), "{msg}");
        assert!(!msg.contains(&other.display().to_string()), "{msg}");
    }

    #[test]
    fn another_checkout_of_the_same_repository_stays_unqualified() {
        let tmp = tempfile::tempdir().unwrap();
        let mine = git_root(tmp.path(), "mine");
        let twin = git_root(tmp.path(), "twin");
        name_repo(&mine, "same");
        name_repo(&twin, "same");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&twin, "docs/t.md"), None);

        assert_eq!(grammar_form_of(&cat.conn, &mine, "id-t").unwrap(), "[[t]]");
    }

    #[test]
    fn a_token_outside_the_grammar_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(
            &cat,
            "id-target",
            &at(&root, "docs/target.md"),
            Some("target-slug"),
        );

        let msg = refusal(grammar_form_of(&cat.conn, &root, "target-slug:ABCD-1"));
        assert!(msg.contains("ABCD-1"), "{msg}");
    }

    #[test]
    fn an_unknown_or_rootless_target_is_refused_without_naming_the_reference() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(
            &cat,
            "0123456789abcdef",
            "/nonexistent-codescout-test-root/docs/x.md",
            None,
        );

        let unknown = refusal(grammar_form_of(&cat.conn, &root, "fedcba9876543210"));
        assert!(!unknown.contains("fedcba9876543210"), "{unknown}");
        let rootless = refusal(grammar_form_of(&cat.conn, &root, "0123456789abcdef"));
        assert!(rootless.contains("git"), "{rootless}");
        assert!(!rootless.contains("0123456789abcdef"), "{rootless}");
        assert!(
            !rootless.contains("/nonexistent-codescout-test-root"),
            "{rootless}"
        );
    }

    /// A linked worktree of `main`: a directory whose `.git` is a pointer file into `main`.
    fn linked_worktree(base: &Path, main: &Path, name: &str) -> PathBuf {
        let worktree = base.join(name);
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(
            worktree.join(".git"),
            format!("gitdir: {}/.git/worktrees/{name}\n", main.display()),
        )
        .unwrap();
        worktree
    }

    #[test]
    fn a_cite_from_a_worktree_to_its_main_checkout_needs_no_committed_name() {
        let tmp = tempfile::tempdir().unwrap();
        let main = git_root(tmp.path(), "main");
        let worktree = linked_worktree(tmp.path(), &main, "wt");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&main, "docs/t.md"), Some("t-slug"));

        // Neither checkout holds a repo.toml: one repository, so the plain key is right.
        assert_eq!(
            grammar_form_of(&cat.conn, &worktree, "id-t").unwrap(),
            "[[t]]"
        );
        assert_eq!(
            grammar_form_of(&cat.conn, &worktree, "t-slug:F-3").unwrap(),
            "[[t:F-3]]"
        );
    }

    #[test]
    fn a_cite_from_the_main_checkout_to_one_of_its_worktrees_needs_no_committed_name() {
        let tmp = tempfile::tempdir().unwrap();
        let main = git_root(tmp.path(), "main");
        let worktree = linked_worktree(tmp.path(), &main, "wt");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&worktree, "docs/t.md"), None);

        assert_eq!(grammar_form_of(&cat.conn, &main, "id-t").unwrap(), "[[t]]");
    }

    #[test]
    fn a_worktree_of_another_repository_is_still_another_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let mine = git_root(tmp.path(), "mine");
        let other = git_root(tmp.path(), "other");
        let other_worktree = linked_worktree(tmp.path(), &other, "other-wt");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&other_worktree, "docs/t.md"), None);

        let msg = refusal(grammar_form_of(&cat.conn, &mine, "id-t"));
        assert!(msg.contains("repo.toml"), "{msg}");
        assert!(!msg.contains(&other.display().to_string()), "{msg}");
    }

    #[test]
    fn a_folder_index_entry_ref_is_cited_by_its_folder_with_the_token() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(
            &cat,
            "id-area-readme",
            &at(&root, "docs/area/readme.md"),
            Some("area-slug"),
        );

        assert_eq!(
            grammar_form_of(&cat.conn, &root, "area-slug:F-3").unwrap(),
            "[[area:F-3]]"
        );
    }

    /// A directory under `base` whose `.git` is a pointer file holding `gitdir: <pointer>`.
    fn pointer_root(base: &Path, rel: &str, pointer: &str) -> PathBuf {
        let root = base.join(rel);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(".git"), format!("gitdir: {pointer}\n")).unwrap();
        root
    }

    #[test]
    fn two_worktrees_of_one_main_checkout_are_one_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let main = git_root(tmp.path(), "main");
        let first = linked_worktree(tmp.path(), &main, "wt-one");
        let second = linked_worktree(tmp.path(), &main, "wt-two");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&second, "docs/t.md"), None);

        assert_eq!(grammar_form_of(&cat.conn, &first, "id-t").unwrap(), "[[t]]");
    }

    #[test]
    fn two_sibling_submodules_are_two_repositories() {
        let tmp = tempfile::tempdir().unwrap();
        let _superproject = git_root(tmp.path(), "super");
        let sub_a = pointer_root(&tmp.path().join("super"), "a", "../.git/modules/a");
        let sub_b = pointer_root(&tmp.path().join("super"), "b", "../.git/modules/b");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&sub_a, "docs/t.md"), None);

        let msg = refusal(grammar_form_of(&cat.conn, &sub_b, "id-t"));
        assert!(msg.contains("repo.toml"), "{msg}");
    }

    #[test]
    fn a_superproject_and_its_submodule_are_two_repositories() {
        let tmp = tempfile::tempdir().unwrap();
        let superproject = git_root(tmp.path(), "super");
        let absolute = format!("{}/.git/modules/sub", superproject.display());
        let sub = pointer_root(&superproject, "sub", &absolute);
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&sub, "docs/t.md"), None);
        row(&cat, "id-s", &at(&superproject, "docs/s.md"), None);

        let into_submodule = refusal(grammar_form_of(&cat.conn, &superproject, "id-t"));
        assert!(into_submodule.contains("repo.toml"), "{into_submodule}");
        let out_of_submodule = refusal(grammar_form_of(&cat.conn, &sub, "id-s"));
        assert!(out_of_submodule.contains("repo.toml"), "{out_of_submodule}");
    }

    #[test]
    fn worktrees_with_relative_pointers_of_different_repositories_are_two_repositories() {
        // The `is_absolute()` clause is pinned here only through the process cwd (a relative `../..`
        // resolves against it for the directory check); mutation 3 of fix round 2 (drop the gate, the
        // absolute check and the directory check) is the cwd-independent evidence.
        let tmp = tempfile::tempdir().unwrap();
        let _a = git_root(tmp.path(), "a");
        let _b = git_root(tmp.path(), "b");
        let pointer = "../../.git/worktrees/x";
        let wt_a = pointer_root(&tmp.path().join("a"), ".worktrees/x", pointer);
        let wt_b = pointer_root(&tmp.path().join("b"), ".worktrees/x", pointer);
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&wt_b, "docs/t.md"), None);

        let msg = refusal(grammar_form_of(&cat.conn, &wt_a, "id-t"));
        assert!(msg.contains("repo.toml"), "{msg}");
    }

    #[test]
    fn worktrees_pointing_into_a_main_with_no_git_directory_are_not_one_repository() {
        let tmp = tempfile::tempdir().unwrap();
        // `ghost` holds no `.git` directory: the pointers name a repository that is not there.
        let ghost = tmp.path().join("ghost");
        let first = linked_worktree(tmp.path(), &ghost, "wt-one");
        let second = linked_worktree(tmp.path(), &ghost, "wt-two");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&second, "docs/t.md"), None);

        let msg = refusal(grammar_form_of(&cat.conn, &first, "id-t"));
        assert!(msg.contains("repo.toml"), "{msg}");
    }

    #[test]
    fn a_worktree_of_a_submodule_is_not_the_superprojects_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let superproject = git_root(tmp.path(), "super");
        // `git worktree add` inside the submodule: the pointer is absolute, has a `worktrees`
        // component, and cuts at the superproject's `.git`, but its git dir is the submodule's.
        let absolute = format!("{}/.git/modules/sub/worktrees/wt", superproject.display());
        let sub_worktree = pointer_root(tmp.path(), "sub-wt", &absolute);
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-t", &at(&sub_worktree, "docs/t.md"), None);
        row(&cat, "id-s", &at(&superproject, "docs/s.md"), None);

        let into_worktree = refusal(grammar_form_of(&cat.conn, &superproject, "id-t"));
        assert!(into_worktree.contains("repo.toml"), "{into_worktree}");
        let out_of_worktree = refusal(grammar_form_of(&cat.conn, &sub_worktree, "id-s"));
        assert!(out_of_worktree.contains("repo.toml"), "{out_of_worktree}");
    }

    #[test]
    fn cites_line_of_nothing_is_empty() {
        assert_eq!(cites_line(&[]), "");
    }

    #[test]
    fn cites_line_keeps_order_and_drops_repeats() {
        assert_eq!(
            cites_line(&["[[b]]".into(), "[[a:F-1]]".into(), "[[b]]".into()]),
            "**Cites:** [[b]], [[a:F-1]]"
        );
    }

    #[test]
    fn with_cites_appends_one_labelled_line() {
        let section = PendingSection {
            title: "t".into(),
            body: "x\n".into(),
            anchor_heading: "## Template".into(),
            index_row: None,
        };
        let with = with_cites(&section, &["[[a]]".into()]);
        assert_eq!(with.body, "x\n\n**Cites:** [[a]]");
        assert_eq!(
            (with.title.as_str(), with.anchor_heading.as_str()),
            ("t", "## Template")
        );
        assert_eq!(with_cites(&section, &[]).body, "x\n");
    }
    /// The reference a citation text such as `[[plan]]` names.
    fn reference(text: &str) -> Reference {
        parse_target(text.trim_start_matches("[[").trim_end_matches("]]"))
    }

    /// `document_id_of` in a plain session of `root` for the citation `text`.
    fn resolve(cat: &Catalog, root: &Path, text: &str) -> anyhow::Result<String> {
        document_id_of(&cat.conn, root, None, &reference(text), KeyUse::Read)
    }

    #[test]
    fn a_unique_key_resolves_to_its_row_id() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-conv", &at(&root, "docs/conventions.md"), None);
        row(&cat, "id-other", &at(&root, "docs/other.md"), None);

        assert_eq!(resolve(&cat, &root, "[[conventions]]").unwrap(), "id-conv");
        assert_eq!(resolve(&cat, &root, "[[other]]").unwrap(), "id-other");
    }

    #[test]
    fn a_folder_index_resolves_under_its_folders_key() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(
            &cat,
            "id-streams",
            &at(&root, "docs/trackers/streams/readme.md"),
            None,
        );
        row(&cat, "id-guides", &at(&root, "docs/guides/README.md"), None);

        assert_eq!(resolve(&cat, &root, "[[streams]]").unwrap(), "id-streams");
        assert_eq!(resolve(&cat, &root, "[[guides]]").unwrap(), "id-guides");
    }

    #[test]
    fn a_shared_key_is_refused_naming_every_holder_and_the_hex_remedy() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-a-notes", &at(&root, "docs/a/notes.md"), None);
        row(&cat, "id-b-notes", &at(&root, "docs/b/notes.md"), None);

        let msg = refusal(resolve(&cat, &root, "[[notes]]"));
        assert!(
            msg.contains("docs/a/notes.md") && msg.contains("docs/b/notes.md"),
            "{msg}"
        );
        assert!(msg.contains("16-hex"), "{msg}");
        // Two live rows for one moved file give the same refusal; the remedy for a stale row is
        // named beside the hex one, so the caller does not pick a row whose file is gone.
        assert!(
            msg.contains("moved or deleted") && msg.contains("librarian(action=\"reindex\")"),
            "{msg}"
        );
        assert!(!msg.contains(&root.display().to_string()), "{msg}");
        assert!(
            !msg.contains("id-a-notes") && !msg.contains("id-b-notes"),
            "{msg}"
        );
    }

    #[test]
    fn an_uncatalogued_key_is_refused_naming_the_catalog_as_the_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/ghost.md"), "# ghost\n").unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-other", &at(&root, "docs/other.md"), None);

        let msg = refusal(resolve(&cat, &root, "[[ghost]]"));
        assert!(
            msg.contains("ghost") && msg.contains("catalog") && msg.contains("reindex"),
            "{msg}"
        );
        assert!(msg.contains("16-hex"), "{msg}");
        assert!(!msg.contains(&root.display().to_string()), "{msg}");
    }

    #[test]
    fn a_row_marked_missing_is_not_resolved() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-gone", &at(&root, "docs/gone.md"), None);
        cat.conn
            .execute(
                "UPDATE artifact SET missing_since = 1 WHERE id = 'id-gone'",
                [],
            )
            .unwrap();

        let msg = refusal(resolve(&cat, &root, "[[gone]]"));
        assert!(
            msg.contains("gone") && msg.contains("catalog") && msg.contains("reindex"),
            "{msg}"
        );
        assert!(!msg.contains("id-gone"), "{msg}");
    }

    #[test]
    fn a_worktree_copy_is_not_a_collision() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-plan", &at(&root, "docs/plan.md"), None);
        row(
            &cat,
            "id-copy",
            &at(&root, ".worktrees/w/docs/plan.md"),
            None,
        );

        assert_eq!(resolve(&cat, &root, "[[plan]]").unwrap(), "id-plan");
    }

    #[test]
    fn a_document_outside_the_key_space_is_refused_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        config(&root, "key-space.toml", "exclude = [\"contrib/**\"]\n");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-notes", &at(&root, "contrib/notes.md"), None);

        let msg = refusal(resolve(&cat, &root, "[[notes]]"));
        assert!(
            msg.contains("lies outside the key space") && msg.contains("key-space.toml"),
            "{msg}"
        );
        assert!(!msg.contains(&root.display().to_string()), "{msg}");
        assert!(!msg.contains("id-notes"), "{msg}");
    }

    #[test]
    fn the_own_repo_qualifier_resolves_and_another_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        name_repo(&root, "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-conv", &at(&root, "docs/conventions.md"), None);

        assert_eq!(
            resolve(&cat, &root, "[[mine/conventions]]").unwrap(),
            "id-conv"
        );
        let msg = refusal(resolve(&cat, &root, "[[other/conventions]]"));
        assert!(msg.contains("report-only"), "{msg}");
        assert!(!msg.contains("id-conv"), "{msg}");
    }

    #[test]
    fn a_qualifier_is_refused_when_the_repo_has_no_committed_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-conv", &at(&root, "docs/conventions.md"), None);

        let msg = refusal(resolve(&cat, &root, "[[mine/conventions]]"));
        assert!(msg.contains("report-only"), "{msg}");
    }

    #[test]
    fn an_entry_reference_is_an_internal_error_not_a_refusal() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();

        let err = resolve(&cat, &root, "[[conventions:F-3]]").unwrap_err();
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_none(),
            "{err:#}"
        );
        assert!(format!("{err:#}").contains("internal"), "{err:#}");
    }

    #[test]
    fn resolution_inverts_grammar_form_of() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let cat = Catalog::open_in_memory().unwrap();
        let docs = [
            ("id-alpha", "docs/alpha.md"),
            ("id-beta", "docs/guides/beta.md"),
            ("id-streams", "docs/trackers/streams/README.md"),
            ("id-root", "README.md"),
            ("id-delta", "notes/delta-two.md"),
        ];
        for (id, rel) in docs {
            row(&cat, id, &at(&root, rel), None);
        }

        for (id, _) in docs {
            let form = grammar_form_of(&cat.conn, &root, id).unwrap();
            assert_eq!(resolve(&cat, &root, &form).unwrap(), id, "{form}");
        }
    }

    #[test]
    fn a_worktree_row_wins_over_its_main_twin() {
        let tmp = tempfile::tempdir().unwrap();
        let main = git_root(tmp.path(), "mine");
        let wt = linked_worktree(tmp.path(), &main, "wt");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-main", &at(&main, "docs/plan.md"), None);
        row(&cat, "id-shadow", &at(&wt, "docs/plan.md"), None);
        row(&cat, "id-unforked", &at(&main, "docs/unforked.md"), None);
        let plan = reference("[[plan]]");

        assert_eq!(
            document_id_of(&cat.conn, &main, Some(&wt), &plan, KeyUse::Read).unwrap(),
            "id-shadow"
        );
        assert_eq!(
            document_id_of(
                &cat.conn,
                &main,
                Some(&wt),
                &reference("[[unforked]]"),
                KeyUse::Read
            )
            .unwrap(),
            "id-unforked",
            "a main row the worktree has not forked resolves in a worktree session"
        );
        assert_eq!(
            document_id_of(&cat.conn, &main, None, &plan, KeyUse::Read).unwrap(),
            "id-main"
        );
    }

    #[test]
    fn a_worktree_only_document_resolves() {
        let tmp = tempfile::tempdir().unwrap();
        let main = git_root(tmp.path(), "mine");
        let wt = linked_worktree(tmp.path(), &main, "wt");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-only", &at(&wt, "docs/only.md"), None);
        let only = reference("[[only]]");

        assert_eq!(
            document_id_of(&cat.conn, &main, Some(&wt), &only, KeyUse::Read).unwrap(),
            "id-only"
        );
        let msg = refusal(document_id_of(&cat.conn, &main, None, &only, KeyUse::Read));
        assert!(msg.contains("catalog") && msg.contains("reindex"), "{msg}");
    }

    #[test]
    fn a_worktree_twin_is_not_a_collision_but_a_second_path_is() {
        let tmp = tempfile::tempdir().unwrap();
        let main = git_root(tmp.path(), "mine");
        let wt = linked_worktree(tmp.path(), &main, "wt");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-a", &at(&main, "docs/a/notes.md"), None);
        row(&cat, "id-a-wt", &at(&wt, "docs/a/notes.md"), None);
        let notes = reference("[[notes]]");

        assert_eq!(
            document_id_of(&cat.conn, &main, Some(&wt), &notes, KeyUse::Read).unwrap(),
            "id-a-wt"
        );

        row(&cat, "id-b-wt", &at(&wt, "docs/b/notes.md"), None);
        let msg = refusal(document_id_of(
            &cat.conn,
            &main,
            Some(&wt),
            &notes,
            KeyUse::Read,
        ));
        assert!(
            msg.contains("docs/a/notes.md") && msg.contains("docs/b/notes.md"),
            "{msg}"
        );
        assert!(!msg.contains(&wt.display().to_string()), "{msg}");
        assert!(!msg.contains(&main.display().to_string()), "{msg}");
    }

    /// Bug 9cc05c1207754967: for a write, the one row with the key must have a file, at its own
    /// path or at the same path in the session's checkout (where a worktree session's write to a
    /// main row lands). A read is not refused.
    #[test]
    fn a_write_refuses_a_lone_row_with_no_file_in_either_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let main = git_root(tmp.path(), "mine");
        let wt = linked_worktree(tmp.path(), &main, "wt");
        let cat = Catalog::open_in_memory().unwrap();
        row(&cat, "id-main", &at(&main, "docs/plan.md"), None);
        row(&cat, "id-shadow", &at(&wt, "docs/forked.md"), None);
        let plan = reference("[[plan]]");
        let forked = reference("[[forked]]");
        let write = |main_root: &Path, wt_root: Option<&Path>, r: &Reference| {
            document_id_of(&cat.conn, main_root, wt_root, r, KeyUse::Write)
        };

        // No file anywhere: a write is refused with the reindex remedy, a read resolves.
        for wt_root in [None, Some(wt.as_path())] {
            let msg = refusal(write(&main, wt_root, &plan));
            assert_eq!(
                msg,
                "the key `plan` names a catalogued document whose file docs/plan.md is not on \
                 disk; if it was moved or deleted, run librarian(action=\"reindex\") and retry, \
                 or pass the 16-hex id of the document you mean",
                "{wt_root:?}"
            );
            assert!(!msg.contains(&main.display().to_string()), "{msg}");
            assert_eq!(
                document_id_of(&cat.conn, &main, wt_root, &plan, KeyUse::Read).unwrap(),
                "id-main"
            );
        }
        assert!(refusal(write(&main, Some(&wt), &forked)).contains("reindex"));

        // The main row's file only in the worktree: the worktree session's write lands there.
        std::fs::create_dir_all(wt.join("docs")).unwrap();
        std::fs::write(wt.join("docs/plan.md"), "# Plan\n").unwrap();
        assert_eq!(write(&main, Some(&wt), &plan).unwrap(), "id-main");
        assert!(
            refusal(write(&main, None, &plan)).contains("reindex"),
            "a plain session of main sees no file"
        );

        // The row's own file: a write resolves in both sessions.
        std::fs::create_dir_all(main.join("docs")).unwrap();
        std::fs::write(main.join("docs/plan.md"), "# Plan\n").unwrap();
        assert_eq!(write(&main, None, &plan).unwrap(), "id-main");
        std::fs::write(wt.join("docs/forked.md"), "# Forked\n").unwrap();
        assert_eq!(write(&main, Some(&wt), &forked).unwrap(), "id-shadow");
    }
}
