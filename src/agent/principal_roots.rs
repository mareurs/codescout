//! The project root each calling agent has of its own.
//!
//! Kept on [`Agent`] beside the workspace registry, not inside it: `Agent::activate`
//! clears the registry, and one caller's activation must not drop another's root.
//! A root is only a path; the workspace it names is loaded again on demand.

use std::collections::HashSet;
use std::path::PathBuf;

use super::Agent;
use crate::tools::agent_records::AgentRecords;

/// Longest chain of parent links a lookup follows.
// cap-class: NOT_A_CAP — bounds a walk over session links; no returned content is cut
const MAX_LINK_STEPS: usize = 8;

impl Agent {
    /// Save every root given from now on in `records`, and read there the ones an
    /// earlier server process saved. The first call wins.
    pub(crate) fn keep_roots_in(&self, records: AgentRecords) {
        let _ = self.root_records.set(records);
    }

    /// Give `principal` a root of its own.
    pub async fn set_principal_root(&self, principal: &str, root: PathBuf) {
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        if let Some(records) = self.root_records.get() {
            records.save_root(principal, &root);
        }
        self.principal_roots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(principal.to_string(), root);
    }

    /// Take the saved roots in place of the held ones: a server that served since then can have
    /// saved newer ones. A held root that is not saved stays.
    pub(crate) fn reread_principal_roots(&self) {
        let Some(records) = self.root_records.get() else {
            return;
        };
        let mut held = self
            .principal_roots
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for (principal, root) in held.iter_mut() {
            if let Some(saved) = records.saved_root(principal) {
                *root = saved;
            }
        }
    }

    /// The root `principal` itself was given, if any: by this process, else saved
    /// by an earlier one.
    pub async fn principal_root(&self, principal: &str) -> Option<PathBuf> {
        let held = self
            .principal_roots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(principal)
            .cloned();
        held.or_else(|| self.root_records.get()?.saved_root(principal))
    }

    /// The root of `key`, else of the nearest ancestor `parent_of` names that has one.
    /// Follows at most [`MAX_LINK_STEPS`] links and stops at a key it has seen.
    pub(crate) async fn inherited_principal_root(
        &self,
        key: &str,
        parent_of: impl Fn(&str) -> Option<String>,
    ) -> Option<PathBuf> {
        let mut seen = HashSet::new();
        let mut key = key.to_string();
        for _ in 0..=MAX_LINK_STEPS {
            if let Some(root) = self.principal_root(&key).await {
                return Some(root);
            }
            seen.insert(key.clone());
            key = parent_of(&key).filter(|parent| !seen.contains(parent))?;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::agent_records::AgentRecords;

    #[tokio::test]
    async fn a_lookup_follows_at_most_eight_links() {
        let agent = Agent::new(None).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        agent
            .set_principal_root("s8", root.path().to_path_buf())
            .await;
        let parent = |key: &str| {
            let n: u32 = key.strip_prefix('s')?.parse().ok()?;
            Some(format!("s{}", n + 1))
        };

        assert!(agent.inherited_principal_root("s0", parent).await.is_some());
        // Nine links away.
        agent.principal_roots.lock().unwrap().clear();
        agent
            .set_principal_root("s9", root.path().to_path_buf())
            .await;
        assert_eq!(agent.inherited_principal_root("s0", parent).await, None);
    }

    /// A second `Agent` over the same state directory is the server after a restart.
    async fn agent_over(state: &std::path::Path) -> Agent {
        let agent = Agent::new(None).await.unwrap();
        agent.keep_roots_in(AgentRecords::new(Some(state.to_path_buf())));
        agent
    }

    #[tokio::test]
    async fn a_root_survives_a_restart() {
        let state = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(project.path()).unwrap();
        agent_over(state.path())
            .await
            .set_principal_root("sess-1/agent-a", root.clone())
            .await;

        let after = agent_over(state.path()).await;

        assert_eq!(after.principal_root("sess-1/agent-a").await, Some(root));
        assert_eq!(after.principal_root("sess-1/agent-b").await, None);
        assert_eq!(after.principal_root("sess-1").await, None);
    }

    #[tokio::test]
    async fn a_root_that_another_server_saved_since_is_read_again() {
        let state = tempfile::tempdir().unwrap();
        let projects = tempfile::tempdir().unwrap();
        let root = |name: &str| {
            let root = projects.path().join(name);
            std::fs::create_dir_all(&root).unwrap();
            root.canonicalize().unwrap()
        };
        let old = agent_over(state.path()).await;
        old.set_principal_root("sess/agent-a", root("one")).await;
        // No file name, so it is held only.
        old.set_principal_root("a.b", root("held")).await;
        let new = agent_over(state.path()).await;
        new.set_principal_root("sess/agent-a", root("two")).await;

        old.reread_principal_roots();

        assert_eq!(old.principal_root("sess/agent-a").await, Some(root("two")));
        assert_eq!(old.principal_root("a.b").await, Some(root("held")));
    }

    /// A root whose directory is gone is still the caller's root: the call must fail there, not
    /// land in the default project.
    #[tokio::test]
    async fn a_saved_root_whose_directory_is_gone_is_still_restored() {
        let state = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(project.path()).unwrap();
        agent_over(state.path())
            .await
            .set_principal_root("ses_child", root.clone())
            .await;
        drop(project);

        let after = agent_over(state.path()).await;

        assert_eq!(after.principal_root("ses_child").await, Some(root));
    }

    #[tokio::test]
    async fn a_principal_that_is_not_a_safe_file_name_is_not_saved() {
        let state = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        for principal in ["../escape", "a/b/c", "a.b", "sess/", ""] {
            agent_over(state.path())
                .await
                .set_principal_root(principal, project.path().to_path_buf())
                .await;
            let after = agent_over(state.path()).await;
            assert_eq!(after.principal_root(principal).await, None, "{principal:?}");
        }
        assert!(!state.path().join("escape").exists());
    }
}
