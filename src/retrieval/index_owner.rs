//! Which repository owns a `project_id` in the shared vector store.
//!
//! The Qdrant store keys every chunk on `[project] name` alone. Two checkouts that carry the same name
//! (a copied fixture, a clone) share one set of chunks, so indexing one deletes the other's. This record
//! lets `sync_project` see the second repository before it writes, and refuse.
//!
//! The owner is the **main checkout**: a linked worktree of the same repository has the same identity, so a
//! worktree keeps reading and extending its main checkout's index (the main + delta overlay in
//! `retrieval::sync`). Only another repository is a conflict.
//!
//! The record sits in the per-user data directory, not in the runtime directory that `index_lock` uses: a
//! reboot clears that one, and an owner forgotten at a reboot is an owner nobody checks. It sits outside
//! any repository, for the reason `index_lock` gives. It covers one machine. A store shared by several
//! machines is not covered.

use anyhow::Result;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Where the records live in production. `None` in test builds, so a test that does not name a directory
/// writes nothing into the real one (the same stance as `ambient_exe_deleted` in `retrieval::sync`).
pub fn default_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    dirs::data_local_dir().map(|d| d.join("codescout").join("index-owners"))
}

/// The repository a checkout belongs to: the main checkout for a linked worktree, else the root itself.
pub fn identity_of(root: &Path) -> PathBuf {
    let main =
        crate::util::path_security::worktree_main_root(root).unwrap_or_else(|| root.to_path_buf());
    std::fs::canonicalize(&main).unwrap_or(main)
}

/// The record of `project_id` in `dir`. Hashed, so any id maps to a safe file name.
pub fn record_path(dir: &Path, project_id: &str) -> PathBuf {
    let mut h = Sha256::new();
    h.update(project_id.as_bytes());
    let digest = format!("{:x}", h.finalize());
    dir.join(format!("{}.owner", &digest[..16]))
}

fn write_record(path: &Path, project_id: &str, owner: &Path) {
    let result = path
        .parent()
        .map(std::fs::create_dir_all)
        .transpose()
        .and_then(|_| std::fs::write(path, format!("{project_id}\n{}\n", owner.display())));
    if let Err(e) = result {
        // Housekeeping, not correctness: a record that cannot be written leaves the check where it was.
        tracing::warn!(record = %path.display(), error = %e, "index owner record not written");
    }
}

/// Record `root`'s repository as the owner of `project_id`, or refuse when another repository holds it.
///
/// A record whose owner directory no longer exists is taken over: a deleted or moved checkout must not
/// lock the name for ever. A record that cannot be read does not block.
pub fn claim(dir: &Path, project_id: &str, root: &Path) -> Result<()> {
    let me = identity_of(root);
    let path = record_path(dir, project_id);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            write_record(&path, project_id, &me);
            return Ok(());
        }
        Err(e) => {
            tracing::warn!(record = %path.display(), error = %e, "index owner record not read");
            return Ok(());
        }
    };
    let Some(owner) = text.lines().nth(1).map(PathBuf::from) else {
        write_record(&path, project_id, &me);
        return Ok(());
    };
    if owner == me {
        return Ok(());
    }
    if !owner.is_dir() {
        write_record(&path, project_id, &me);
        return Ok(());
    }
    Err(crate::error::RecoverableError::with_hint(
        format!(
            "the index of project '{project_id}' belongs to another repository, {}. This checkout, {}, \
             has the same [project] name, and indexing it would delete the chunks of the other. \
             Nothing was changed.",
            owner.display(),
            me.display()
        ),
        format!(
            "Give this checkout its own name: set `name` under [project] in {}/.codescout/project.toml, \
             then index again. If {} no longer needs the index, delete {} and index again.",
            root.display(),
            owner.display(),
            path.display()
        ),
    )
    .into())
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
    fn an_id_with_separators_and_spaces_maps_to_a_safe_file_name() {
        let t = tempfile::tempdir().unwrap();
        let p = record_path(t.path(), "lib:my lib/../x");
        assert_eq!(p.parent(), Some(t.path()));
        assert!(p.file_name().unwrap().to_str().unwrap().ends_with(".owner"));
    }
}
