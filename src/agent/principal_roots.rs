//! The project root each calling agent has of its own.
//!
//! Kept on [`Agent`] beside the workspace registry, not inside it: `Agent::activate`
//! clears the registry, and one caller's activation must not drop another's root.
//! A root is only a path; the workspace it names is loaded again on demand.

use std::collections::HashSet;
use std::path::PathBuf;

use super::Agent;

/// Longest chain of parent links a lookup follows.
// cap-class: NOT_A_CAP — bounds a walk over session links; no returned content is cut
const MAX_LINK_STEPS: usize = 8;

impl Agent {
    /// Give `principal` a root of its own. Held until the server exits.
    pub async fn set_principal_root(&self, principal: &str, root: PathBuf) {
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        self.principal_roots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(principal.to_string(), root);
    }

    /// The root `principal` itself was given, if any.
    pub async fn principal_root(&self, principal: &str) -> Option<PathBuf> {
        self.principal_roots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(principal)
            .cloned()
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
}
