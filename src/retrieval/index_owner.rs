//! Which repository owns a `project_id` in the shared vector store.
//!
//! A store that several projects use keys every chunk on the project's name alone: Qdrant, and a
//! sqlite-vec directory outside the checkout (`CODESCOUT_SQLITE_DIR`). Two checkouts with the same name
//! (a copied fixture, a clone) share one set of chunks, so indexing one deletes the other's. This record
//! lets `sync_project` see the second repository before it writes, and refuse.
//!
//! The owner is the **main checkout**: a linked worktree of the same repository has the same identity, so a
//! worktree keeps reading and extending its main checkout's index (the main + delta overlay in
//! `retrieval::sync`). Another repository is a conflict, and so is the same directory below the root
//! of another checkout: the first one that is indexed holds the name ([`other_checkout_remedy`]).
//!
//! A reader asks [`other_owner`] first: a search, a status or a probe that finds chunks under its name
//! has found another repository's when the record says so.
//!
//! The record for Qdrant sits in the per-user data directory, not in the runtime directory that
//! `index_lock` uses: a reboot clears that one, and an owner forgotten at a reboot is an owner nobody
//! checks. It sits outside any repository, for the reason `index_lock` gives. It covers one machine. A
//! store shared by several machines is not covered. The record for a shared sqlite-vec directory sits
//! in that directory ([`dir_of_sqlite`]).
//!
//! The semantic memory points have the same kind of record in a directory of their own
//! ([`memory_dir`]), because a project can have memories and no index. There a second checkout is not
//! refused: it gets another key (`crate::memory::checkout`).

use anyhow::Result;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Where the records for Qdrant live in production. `None` in test builds, so a test that does not
/// name a directory writes nothing into the real one (the same stance as `ambient_exe_deleted` in `retrieval::sync`).
pub fn default_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    dirs::data_local_dir().map(|d| d.join("codescout").join("index-owners"))
}

/// Where the records of the memory names in the Qdrant store live. `None` in test builds, as
/// [`default_dir`].
pub fn memory_dir() -> Option<PathBuf> {
    Some(default_dir()?.with_file_name("memory-owners"))
}

/// Where the records of the sqlite-vec code store in `store` live, for a client opened at `root`.
/// `None` when the store lies in the `.codescout` of that checkout, or of its main checkout: a record
/// there would go with a copy of the checkout and name the original. So another project that is
/// pointed at that store by `CODESCOUT_SQLITE_DIR` is not seen from the checkout that holds it.
pub(crate) fn dir_of_sqlite(store: &Path, root: Option<&Path>) -> Option<PathBuf> {
    let main = root
        .and_then(crate::prompts::detect_worktree_info)
        .and_then(|info| info.main_repo);
    let at = resolved(store);
    let private = root
        .into_iter()
        .chain(main.as_deref())
        .any(|checkout| at.starts_with(resolved(&checkout.join(".codescout"))));
    (!private).then(|| store.join("index-owners"))
}

/// `path` as an absolute path without links, also when its last directories do not exist yet.
fn resolved(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    path.ancestors()
        .find_map(|dir| {
            let below = path.strip_prefix(dir).ok()?;
            Some(std::fs::canonicalize(dir).ok()?.join(below))
        })
        .unwrap_or_else(|| path.clone())
}

/// The repository a checkout belongs to: the main checkout for a linked worktree, else the root itself.
pub fn identity_of(root: &Path) -> PathBuf {
    let main =
        crate::util::path_security::worktree_main_root(root).unwrap_or_else(|| root.to_path_buf());
    std::fs::canonicalize(&main).unwrap_or(main)
}

/// The record of `project_id` in `dir`. Hashed, so any id maps to a safe file name.
pub fn record_path(dir: &Path, project_id: &str) -> PathBuf {
    dir.join(format!(
        "{}.owner",
        &hex_digest(project_id.as_bytes())[..16]
    ))
}

/// SHA-256 of `bytes` in hex.
pub(crate) fn hex_digest(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// The directory the record of `id` names, when it still exists.
pub(crate) fn recorded_owner(dir: &Path, id: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(record_path(dir, id)).ok()?;
    let owner = PathBuf::from(text.lines().nth(1)?);
    owner.is_dir().then_some(owner)
}

/// When the owner of `id` took it, in epoch seconds. `None` for a record without a time.
pub(crate) fn taken_at(dir: &Path, id: &str) -> Option<i64> {
    let text = std::fs::read_to_string(record_path(dir, id)).ok()?;
    text.lines().nth(2)?.parse().ok()
}

fn write_record(path: &Path, project_id: &str, owner: &Path) {
    let result = path
        .parent()
        .map(std::fs::create_dir_all)
        .transpose()
        .and_then(|_| {
            // Atomic: a reader that saw half a record would take the name.
            let now = chrono::Utc::now().timestamp();
            let text = format!("{project_id}\n{}\n{now}\n", owner.display());
            crate::util::fs::atomic_write(path, &text)
        });
    if let Err(e) = result {
        // Housekeeping, not correctness: a record that cannot be written leaves the check where it was.
        tracing::warn!(record = %path.display(), error = %e, "owner record not written");
    }
}

/// Record `me` as the owner of `id`. The answer is the other owner, when an existing directory
/// already holds it; then nothing changes.
///
/// A record whose owner directory no longer exists is taken over: a deleted or moved checkout must not
/// lock the name for ever. A record that cannot be read does not block.
pub(crate) fn take(dir: &Path, id: &str, me: &Path) -> Option<PathBuf> {
    let path = record_path(dir, id);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let owner = text.lines().nth(1).map(PathBuf::from);
            if owner.as_deref() == Some(me) {
                return None;
            }
            if let Some(owner) = owner.filter(|o| o.is_dir()) {
                return Some(owner);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            tracing::warn!(record = %path.display(), error = %e, "owner record not read");
            return None;
        }
    }
    write_record(&path, id, me);
    // Another writer can have found no owner too, and its record can be the last one. This does not
    // see a record that comes later still; the next call does.
    recorded_owner(dir, id).filter(|owner| owner != me)
}

/// Record `root`'s repository as the owner of `project_id`, or refuse when another repository holds it.
/// See [`take`].
pub fn claim(dir: &Path, project_id: &str, root: &Path) -> Result<()> {
    let me = identity_of(root);
    let Some(owner) = take(dir, project_id, &me) else {
        return Ok(());
    };
    if let Some(remedy) = other_checkout_remedy(dir, project_id, root, &owner) {
        return Err(crate::error::RecoverableError::with_hint(
            format!(
                "the index of project '{project_id}' belongs to the same directory in another checkout \
                 of this repository, {}. Indexing {} would delete its chunks. Nothing was changed.",
                owner.display(),
                me.display()
            ),
            remedy,
        )
        .into());
    }
    let path = record_path(dir, project_id);
    Err(crate::error::RecoverableError::with_hint(
        format!(
            "the index of project '{project_id}' belongs to another repository, {}. This checkout, {}, \
             has the same [project] name, and indexing it would delete the chunks of the other. \
             Nothing was changed.",
            owner.display(),
            me.display()
        ),
        format!(
            "If a workspace lists this checkout as a member, run `codescout index` in the workspace \
             root: a new name does not change the key of a member. Else give this checkout its own \
             name: set `name` under [project] in {}/.codescout/project.toml, then index again. If {} \
             no longer needs the index, delete {} and index again.",
            root.display(),
            owner.display(),
            path.display()
        ),
    )
    .into())
}

/// The other repository whose index a reader at `root` would read under `project_id`, or `None` when
/// it may read that index as its own: the record names `root`'s repository, or, for a directory
/// inside a linked worktree, the same directory of the main checkout.
///
/// No readable record, and an owner directory that no longer exists, are `None` too: an index written
/// before the records has none, and a checkout that moved keeps its index. [`claim`] is stricter, and
/// must be: reading the main checkout's index is safe, writing a worktree's files into it is not.
pub fn other_owner(dir: &Path, project_id: &str, root: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(record_path(dir, project_id)).ok()?;
    let owner = PathBuf::from(text.lines().nth(1)?);
    let own = owner == identity_of(root) || Some(&owner) == in_main_checkout(root).as_ref();
    (!own && owner.is_dir()).then_some(owner)
}

/// The directory of the main checkout that a directory below the root of a linked worktree stands
/// for. `None` outside a linked worktree.
fn in_main_checkout(root: &Path) -> Option<PathBuf> {
    let root = std::fs::canonicalize(root).ok()?;
    let checkout = root.ancestors().find(|dir| dir.join(".git").exists())?;
    let main = crate::util::path_security::worktree_main_root(checkout)?;
    let twin = main.join(root.strip_prefix(checkout).ok()?);
    Some(std::fs::canonicalize(&twin).unwrap_or(twin))
}

/// What to do when `owner` holds `project_id` and is the directory `root` in another checkout of the
/// same repository. `None` for any other owner. A new name is no answer here: it would give one
/// workspace member two names.
/// docs/boxes/knowledge/adr/2026-12-30-a-workspace-member-keeps-the-name-in-its-own-project-toml.md
pub(crate) fn other_checkout_remedy(
    dir: &Path,
    project_id: &str,
    root: &Path,
    owner: &Path,
) -> Option<String> {
    let main = in_main_checkout(root).unwrap_or_else(|| identity_of(root));
    if in_main_checkout(owner).as_deref().unwrap_or(owner) != main {
        return None;
    }
    Some(if owner == main {
        format!(
            "The main checkout owns the index of this directory. Run `codescout index` in {}, or in \
             the root of this worktree: that index covers this directory too. A search here with \
             project_id `{project_id}` reads the index of the main checkout.",
            owner.display()
        )
    } else {
        // A directory that only the branches of worktrees have is not in the main checkout.
        let here = if main.is_dir() { main.as_path() } else { root };
        format!(
            "That checkout is a linked worktree. If it no longer needs the index, delete {} and run \
             `codescout index` in {}.",
            record_path(dir, project_id).display(),
            here.display()
        )
    })
}

/// What every reader says when it finds the index of another checkout under its own name.
pub fn owned_elsewhere(project_id: &str, owner: &Path) -> String {
    format!(
        "The index `{project_id}` belongs to another checkout, {}, and this project has none of \
         its own.",
        owner.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(p: &Path, name: &str) -> PathBuf {
        let d = p.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_first_checkout_claims_the_name_and_may_index_again() {
        let t = tempfile::tempdir().unwrap();
        let (owners, a) = (dir(t.path(), "owners"), dir(t.path(), "a"));
        claim(&owners, "widgetsvc", &a).unwrap();
        claim(&owners, "widgetsvc", &a).unwrap();
        assert!(record_path(&owners, "widgetsvc").exists());
    }

    #[test]
    fn a_second_repository_with_the_same_name_is_refused_and_both_are_named() {
        let t = tempfile::tempdir().unwrap();
        let (owners, a, b) = (
            dir(t.path(), "owners"),
            dir(t.path(), "a"),
            dir(t.path(), "b"),
        );
        claim(&owners, "widgetsvc", &a).unwrap();

        let err = claim(&owners, "widgetsvc", &b).unwrap_err();
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("a RecoverableError");
        let (a, b) = (identity_of(&a), identity_of(&b));
        assert!(
            rec.message.contains(&a.display().to_string()),
            "{}",
            rec.message
        );
        assert!(
            rec.message.contains(&b.display().to_string()),
            "{}",
            rec.message
        );
        let hint = rec.hint().expect("a hint");
        assert!(hint.contains("[project]"), "{hint}");
        // The refusal leaves the owner as it was.
        claim(&owners, "widgetsvc", &a).unwrap();
    }

    #[test]
    fn another_name_is_not_a_conflict() {
        let t = tempfile::tempdir().unwrap();
        let (owners, a, b) = (
            dir(t.path(), "owners"),
            dir(t.path(), "a"),
            dir(t.path(), "b"),
        );
        claim(&owners, "one", &a).unwrap();
        claim(&owners, "two", &b).unwrap();
    }

    #[test]
    fn an_owner_that_no_longer_exists_is_taken_over() {
        let t = tempfile::tempdir().unwrap();
        let (owners, a, b) = (
            dir(t.path(), "owners"),
            dir(t.path(), "a"),
            dir(t.path(), "b"),
        );
        claim(&owners, "widgetsvc", &a).unwrap();
        std::fs::remove_dir_all(&a).unwrap();
        claim(&owners, "widgetsvc", &b).unwrap();
        // The new owner holds it now.
        std::fs::create_dir_all(&a).unwrap();
        assert!(claim(&owners, "widgetsvc", &a).is_err());
    }

    /// A linked worktree has the identity of its main checkout, so it shares the project with it.
    #[test]
    fn a_linked_worktree_of_the_owner_is_not_a_conflict() {
        let t = tempfile::tempdir().unwrap();
        let owners = dir(t.path(), "owners");
        let main = dir(t.path(), "main");
        let wt = dir(&main, ".worktrees/feat");
        std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();
        claim(&owners, "codescout", &main).unwrap();
        claim(&owners, "codescout", &wt).unwrap();
        // And the other way round: the worktree claims first.
        let owners2 = dir(t.path(), "owners2");
        claim(&owners2, "codescout", &wt).unwrap();
        claim(&owners2, "codescout", &main).unwrap();
    }

    #[test]
    fn a_reader_is_told_of_the_other_repository_that_owns_the_name() {
        let t = tempfile::tempdir().unwrap();
        let (owners, a, b) = (
            dir(t.path(), "owners"),
            dir(t.path(), "a"),
            dir(t.path(), "b"),
        );
        // An index written before the records has none, and its reader keeps it.
        assert_eq!(other_owner(&owners, "widgetsvc", &b), None);
        claim(&owners, "widgetsvc", &a).unwrap();
        assert_eq!(other_owner(&owners, "widgetsvc", &a), None);
        assert_eq!(other_owner(&owners, "widgetsvc", &b), Some(identity_of(&a)));
        // A checkout that moved keeps the index it had, as `claim` lets it.
        std::fs::remove_dir_all(&a).unwrap();
        assert_eq!(other_owner(&owners, "widgetsvc", &b), None);
    }

    /// A workspace member has no `.git` of its own, so its directory in a linked worktree does not
    /// name the main checkout. It reads the index of the member there all the same.
    #[test]
    fn a_member_directory_in_a_linked_worktree_reads_the_index_of_the_main_checkout() {
        let t = tempfile::tempdir().unwrap();
        let owners = dir(t.path(), "owners");
        let main = dir(t.path(), "main");
        let wt = dir(t.path(), "feat");
        dir(&main, ".git/worktrees/feat");
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();
        let (in_main, in_wt) = (dir(&main, "crates/worker"), dir(&wt, "crates/worker"));
        claim(&owners, "worker", &in_main).unwrap();
        assert_eq!(other_owner(&owners, "worker", &in_wt), None);
        assert_eq!(
            other_owner(&owners, "worker", &dir(&wt, "crates/other")),
            Some(identity_of(&in_main))
        );
        // The other way round, an index built from the worktree is another directory's for main.
        let owners2 = dir(t.path(), "owners2");
        claim(&owners2, "worker", &in_wt).unwrap();
        assert_eq!(other_owner(&owners2, "worker", &in_wt), None);
        assert_eq!(
            other_owner(&owners2, "worker", &in_main),
            Some(identity_of(&in_wt))
        );
    }

    /// `<tmp>/<name>`, a linked worktree of `main`.
    fn worktree(t: &Path, main: &Path, name: &str) -> PathBuf {
        let wt = dir(t, name);
        let meta = dir(main, &format!(".git/worktrees/{name}"));
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
        wt
    }

    /// One directory of a repository keeps one name in every checkout, so no refusal between two of
    /// them says to choose another. Each names what gets an index there.
    // mutation: make `other_checkout_remedy` answer `None`, or swap its two texts.
    #[test]
    fn a_refusal_between_two_checkouts_of_one_directory_never_asks_for_a_new_name() {
        let t = tempfile::tempdir().unwrap();
        let main = dir(t.path(), "main");
        let (wt, wt2) = (
            worktree(t.path(), &main, "feat"),
            worktree(t.path(), &main, "feat2"),
        );
        let [in_main, in_wt, in_wt2] = [&main, &wt, &wt2].map(|c| dir(c, "crates/worker"));
        let refusal = |owners: &Path, root: &Path| {
            let err = claim(owners, "worker", root).unwrap_err();
            let rec = err
                .downcast_ref::<crate::error::RecoverableError>()
                .unwrap();
            let hint = rec.hint().unwrap().to_string();
            assert!(!hint.contains("project.toml"), "{hint}");
            assert!(!hint.contains("[project]"), "{hint}");
            assert!(!rec.message.contains("another repository"), "{rec:?}");
            hint
        };
        let shown = |path: &Path| identity_of(path).display().to_string();

        let owners = dir(t.path(), "owners");
        claim(&owners, "worker", &in_main).unwrap();
        let hint = refusal(&owners, &in_wt);
        assert!(hint.contains("main checkout owns"), "{hint}");
        assert!(hint.contains(&shown(&in_main)), "{hint}");

        // A worktree took the name first: the main checkout, and another worktree, get it back.
        let owners = dir(t.path(), "owners2");
        claim(&owners, "worker", &in_wt).unwrap();
        let record = record_path(&owners, "worker").display().to_string();
        for root in [&in_main, &in_wt2] {
            let hint = refusal(&owners, root);
            assert!(hint.contains(&record), "{hint}");
            assert!(
                hint.contains(&format!("`codescout index` in {}.", shown(&in_main))),
                "{hint}"
            );
        }

        // A directory that the main checkout does not have.
        claim(&owners, "new", &dir(&wt, "crates/new")).unwrap();
        let in_wt2 = dir(&wt2, "crates/new");
        let err = claim(&owners, "new", &in_wt2).unwrap_err();
        let rec = err.downcast_ref::<crate::error::RecoverableError>();
        let hint = rec.unwrap().hint().unwrap().to_string();
        let there = format!("`codescout index` in {}.", in_wt2.display());
        assert!(hint.contains(&there), "{hint}");

        // Another directory of the same worktree is another project.
        let other = claim(&owners, "worker", &dir(&wt2, "crates/other")).unwrap_err();
        assert!(other.to_string().contains("another repository"), "{other}");
    }

    /// Only a sqlite-vec store that another project can use has records, and they lie beside it.
    // mutation: drop the `private` check, or its main checkout, or compare the paths as written.
    #[test]
    fn a_sqlite_store_has_records_only_outside_its_own_checkout() {
        let t = tempfile::tempdir().unwrap();
        let main = dir(t.path(), "main");
        let wt = worktree(t.path(), &main, "feat");
        let shared = t.path().join("shared/not-made-yet");
        let own = main.join(".codescout/embeddings");

        // The default store, before its directory exists and after.
        assert_eq!(dir_of_sqlite(&own, Some(&main)), None);
        std::fs::create_dir_all(&own).unwrap();
        assert_eq!(dir_of_sqlite(&own, Some(&main)), None);
        assert_eq!(
            dir_of_sqlite(&main.join(".codescout/v2"), Some(&main)),
            None
        );
        // A linked worktree reads the store of its main checkout.
        assert_eq!(dir_of_sqlite(&own, Some(&wt)), None);

        for (store, root) in [
            (&shared, Some(&main)),
            (&shared, Some(&wt)),
            (&shared, None),
            (&own, Some(&dir(&main, "crates/worker"))),
        ] {
            let records = dir_of_sqlite(store, root.map(|r| r.as_path()));
            assert_eq!(records, Some(store.join("index-owners")), "{root:?}");
        }

        #[cfg(unix)]
        {
            let link = t.path().join("link");
            std::os::unix::fs::symlink(&main, &link).unwrap();
            let through = link.join(".codescout/embeddings");
            assert_eq!(dir_of_sqlite(&through, Some(&main)), None);
        }
    }

    #[test]
    fn an_id_with_separators_and_spaces_maps_to_a_safe_file_name() {
        let t = tempfile::tempdir().unwrap();
        let p = record_path(t.path(), "lib:my lib/../x");
        assert_eq!(p.parent(), Some(t.path()));
        assert!(p.file_name().unwrap().to_str().unwrap().ends_with(".owner"));
    }
}
