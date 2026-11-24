//! The row-upkeep rule (E6b-R18): whether the old catalog's rows of a checkout are still kept.
//!
//! A mixed umbrella's semantic and structured calls answer from the old catalog (E4b2-R9), so an
//! opted-in checkout's rows stay maintained until every member of every umbrella that contains it
//! has opted in too. [`old_rows_maintained`] makes that a function; it never refuses: an opt-in
//! that cannot be read, of the checkout or of a member, reads as "maintained".

use std::path::Path;

use super::ToolContext;
use crate::librarian::current_project::{is_linked_worktree, lookup_git_root, worktree_main_root};
use crate::librarian::derived::guard::opted_in;

/// The reason doctor gives for a catalog-only identity check it does not run on a checkout whose
/// rows are not maintained (E6b-R20), and `reindex` for the old phase it skips there (R11).
pub(crate) const ROWS_NOT_MAINTAINED: &str = "this checkout's old-catalog rows are not kept: every checkout of its umbrellas reads its derived index";

/// Whether the old catalog's rows of the checkout at `git_root` are still kept: `false` exactly when
/// the context reads the derived index (`ctx.derived` is `DerivedSource::Checkout`), the rollback
/// switch is not set, the checkout has opted in, and every member of every umbrella of
/// `ctx.workspace.umbrellas` that contains the checkout (a member at or above it, or inside it) has
/// a git root that has opted in. A context that does not read the derived index keeps rows: its
/// writes and `reindex` take the old arm, which makes them (Global Constraint 1, ruling T14-W1). A
/// linked worktree uses its main checkout's umbrellas. A checkout
/// in no umbrella needs only its own opt-in. An opt-in git cannot read, and a member with no git
/// repository, keep the rows maintained.
///
/// Unlike `scope::derived_members`, which reads the session's first umbrella only and refuses when
/// an opt-in cannot be read, this reads every umbrella and never refuses. Takes no catalog lock.
pub(crate) fn old_rows_maintained(ctx: &ToolContext, git_root: &Path) -> bool {
    if ctx.derived != super::DerivedSource::Checkout || ctx.derived_writes_off {
        return true;
    }
    if !matches!(opted_in(git_root), Ok(true)) {
        return true;
    }
    let canonical =
        |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let home = if is_linked_worktree(git_root) {
        worktree_main_root(git_root).unwrap_or_else(|| git_root.to_path_buf())
    } else {
        git_root.to_path_buf()
    };
    let home = canonical(&home);
    for umbrella in &ctx.workspace.umbrellas {
        let members: Vec<_> = umbrella.members.iter().map(|m| canonical(m)).collect();
        if !members
            .iter()
            .any(|m| home.starts_with(m) || m.starts_with(&home))
        {
            continue;
        }
        for member in &members {
            let member_opted =
                lookup_git_root(member).is_some_and(|g| matches!(opted_in(&g), Ok(true)));
            if !member_opted {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::derived::guard::IGNORE_LINE;
    use crate::librarian::derived::testkit::{committed_checkout, git};
    use crate::librarian::tools::testfixture::{mixed_umbrella, plain};
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use crate::librarian::workspace::Umbrella;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    /// A temp dir to hold several repositories, and its canonical path.
    fn base() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        (tmp, base)
    }

    /// A repository at `<base>/<name>` with one document committed, opted in or not.
    fn repo(base: &Path, name: &str, opted: bool) -> PathBuf {
        let root = base.join(name);
        let ignore = format!("{IGNORE_LINE}\n");
        let mut files = vec![("docs/a.md", "# A\n")];
        if opted {
            files.push((".gitignore", ignore.as_str()));
        }
        committed_checkout(&root, &files);
        root
    }

    fn umbrella(name: &str, members: &[&Path]) -> Umbrella {
        Umbrella {
            name: name.into(),
            members: members.iter().map(|m| m.to_path_buf()).collect(),
        }
    }

    /// The session in `project`, reading derived, with `umbrellas`; `off` sets the rollback switch.
    fn session(project: CurrentProject, umbrellas: Vec<Umbrella>, off: bool) -> ToolContext {
        let builder = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_umbrellas(umbrellas)
            .with_current_project(Arc::new(project))
            .with_derived_reads();
        if off {
            builder.with_derived_writes_off().build()
        } else {
            builder.build()
        }
    }

    /// Make git unable to open the repository at `root`, as an unreadable opt-in.
    fn break_git(root: &Path) {
        std::fs::write(
            root.join(".git/config"),
            "[core\n\trepositoryformatversion = x\n",
        )
        .unwrap();
    }

    #[test]
    fn a_solo_opted_in_checkout_is_not_maintained() {
        let (_tmp, base) = base();
        let root = repo(&base, "a", true);
        assert!(!old_rows_maintained(
            &session(plain(&root), vec![], false),
            &root
        ));
    }

    #[test]
    fn a_checkout_that_has_not_opted_in_is_maintained() {
        let (_tmp, base) = base();
        let root = repo(&base, "a", false);
        assert!(old_rows_maintained(
            &session(plain(&root), vec![], false),
            &root
        ));
    }

    #[test]
    fn the_rollback_switch_keeps_rows_maintained() {
        let (_tmp, base) = base();
        let root = repo(&base, "a", true);
        assert!(old_rows_maintained(
            &session(plain(&root), vec![], true),
            &root
        ));
        assert!(
            !old_rows_maintained(&session(plain(&root), vec![], false), &root),
            "only the switch differs"
        );
    }

    /// Ruling T14-W1 (Global Constraint 1): a context that does not read the derived index keeps
    /// rows, on an opted-in solo checkout with writes on too: its writes and `reindex` take the old
    /// arm, which makes them.
    // mutation: drop the `ctx.derived != DerivedSource::Checkout` guard of `old_rows_maintained`.
    #[test]
    fn a_context_that_does_not_read_the_derived_index_is_maintained() {
        let (_tmp, base) = base();
        let root = repo(&base, "a", true);
        let absent = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(Arc::new(plain(&root)))
            .build();
        assert_eq!(
            absent.derived,
            crate::librarian::tools::DerivedSource::Absent
        );
        assert!(!absent.derived_writes_off, "precondition: writes on");
        assert!(old_rows_maintained(&absent, &root));
        assert!(
            !old_rows_maintained(&session(plain(&root), vec![], false), &root),
            "only the derived source differs"
        );
    }

    #[test]
    fn a_member_of_a_mixed_umbrella_is_maintained() {
        let (_tmp, root, ctx) = mixed_umbrella(&[("docs/a.md", "# A\n")]);
        assert!(old_rows_maintained(&ctx, &root));
    }

    /// The session's first umbrella is fully opted in, its second is mixed: `scope::derived_members`
    /// reads the first only, the rule reads both.
    #[test]
    fn a_checkout_in_two_umbrellas_is_maintained_while_either_is_mixed() {
        let (_tmp, base) = base();
        let a = repo(&base, "a", true);
        let b = repo(&base, "b", true);
        let c = repo(&base, "c", false);
        let project = CurrentProject {
            umbrella: Some("first".into()),
            ..plain(&a)
        };
        let both = vec![umbrella("first", &[&a, &b]), umbrella("second", &[&a, &c])];
        assert!(old_rows_maintained(
            &session(project.clone(), both, false),
            &a
        ));
        let first_only = vec![umbrella("first", &[&a, &b])];
        assert!(
            !old_rows_maintained(&session(project, first_only, false), &a),
            "without the mixed umbrella the rows stop"
        );
    }

    #[test]
    fn a_fully_opted_in_umbrella_is_not_maintained() {
        let (_tmp, base) = base();
        let a = repo(&base, "a", true);
        let b = repo(&base, "b", true);
        let ctx = session(plain(&a), vec![umbrella("u", &[&a, &b])], false);
        assert!(!old_rows_maintained(&ctx, &a));
    }

    #[test]
    fn a_member_whose_opt_in_git_cannot_read_keeps_its_umbrella_maintained() {
        let (_tmp, base) = base();
        let a = repo(&base, "a", true);
        let b = repo(&base, "b", true);
        let ctx = session(plain(&a), vec![umbrella("u", &[&a, &b])], false);
        assert!(!old_rows_maintained(&ctx, &a), "precondition");
        break_git(&b);
        assert!(
            old_rows_maintained(&ctx, &a),
            "the member's opt-in is unreadable"
        );

        // The checkout's own opt-in, unreadable, keeps its rows too.
        let solo = repo(&base, "solo", true);
        let ctx = session(plain(&solo), vec![], false);
        assert!(!old_rows_maintained(&ctx, &solo), "precondition");
        break_git(&solo);
        assert!(old_rows_maintained(&ctx, &solo));
    }

    #[test]
    fn a_member_with_no_git_repository_keeps_its_umbrella_maintained() {
        let (_tmp, base) = base();
        let a = repo(&base, "a", true);
        let bare = base.join("no-git");
        std::fs::create_dir_all(&bare).unwrap();
        let ctx = session(plain(&a), vec![umbrella("u", &[&a, &bare])], false);
        assert!(old_rows_maintained(&ctx, &a));
    }

    /// A linked worktree outside its main checkout's directory: the umbrella names the main
    /// checkout only, so the rule reaches it through the main root.
    #[test]
    fn a_linked_worktree_follows_its_main_checkouts_umbrellas() {
        let (_tmp, base) = base();
        let main = repo(&base, "main", true);
        let opted = repo(&base, "opted", true);
        let plain_sibling = repo(&base, "plain", false);
        let wt = base.join("wt");
        git(
            &main,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "feat",
                wt.to_str().unwrap(),
            ],
        );
        let project = crate::librarian::current_project::resolve(
            &wt,
            &crate::librarian::workspace::WorkspaceConfig::default(),
        )
        .unwrap();
        assert_eq!(
            project.main_root.as_deref(),
            Some(main.as_path()),
            "precondition"
        );
        assert!(
            !wt.starts_with(&main),
            "precondition: outside the main checkout"
        );

        let mixed = session(
            project.clone(),
            vec![umbrella("u", &[&main, &plain_sibling])],
            false,
        );
        assert!(old_rows_maintained(&mixed, &project.git_root));
        let full = session(
            project.clone(),
            vec![umbrella("u", &[&main, &opted])],
            false,
        );
        assert!(!old_rows_maintained(&full, &project.git_root));
    }
}
