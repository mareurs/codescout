//! Worktree overlay registration rows, read side. `active_roots` lists the roots of the active
//! registrations, whose shadow rows other sessions must not see; `upsert_active` seeds one for tests.
use anyhow::Result;

use super::Catalog;

/// Roots of every ACTIVE registration (for scope exclusion clauses).
pub fn active_roots(cat: &Catalog) -> Result<Vec<String>> {
    let mut stmt = cat
        .conn
        .prepare("SELECT worktree_root FROM worktree_registration WHERE status='active' ORDER BY worktree_root")?;
    let roots = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(roots)
}

/// Insert or re-activate a registration, for tests that seed an overlay.
/// Re-upserting a closed row resets status to `active` and clears `closed_at`;
/// the original `created_at` is preserved on conflict.
#[cfg(test)]
pub fn upsert_active(
    cat: &Catalog,
    worktree_root: &str,
    main_root: &str,
    branch: Option<&str>,
    now: i64,
) -> Result<()> {
    cat.conn.execute(
        "INSERT INTO worktree_registration (worktree_root, main_root, branch, created_at, status, closed_at) \
         VALUES (?1, ?2, ?3, ?4, 'active', NULL) \
         ON CONFLICT(worktree_root) DO UPDATE SET \
           main_root=excluded.main_root, branch=excluded.branch, status='active', closed_at=NULL",
        rusqlite::params![worktree_root, main_root, branch, now],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::Catalog;

    fn set_status(cat: &Catalog, root: &str, status: &str) {
        cat.conn
            .execute(
                "UPDATE worktree_registration SET status=?2 WHERE worktree_root=?1",
                [root, status],
            )
            .unwrap();
    }

    #[test]
    fn active_roots_lists_only_active() {
        let cat = Catalog::open_in_memory().unwrap();
        upsert_active(&cat, "/repo/.worktrees/a", "/repo", None, 1).unwrap();
        upsert_active(&cat, "/repo/.worktrees/b", "/repo", None, 2).unwrap();
        set_status(&cat, "/repo/.worktrees/b", "merged");
        assert_eq!(
            active_roots(&cat).unwrap(),
            vec!["/repo/.worktrees/a".to_string()]
        );
    }

    #[test]
    fn upserting_a_closed_registration_makes_it_active_again() {
        let cat = Catalog::open_in_memory().unwrap();
        upsert_active(&cat, "/repo/.worktrees/a", "/repo", Some("x"), 1).unwrap();
        set_status(&cat, "/repo/.worktrees/a", "merged");
        assert!(active_roots(&cat).unwrap().is_empty());
        upsert_active(&cat, "/repo/.worktrees/a", "/repo", Some("x"), 3).unwrap();
        assert_eq!(
            active_roots(&cat).unwrap(),
            vec!["/repo/.worktrees/a".to_string()]
        );
    }
}
