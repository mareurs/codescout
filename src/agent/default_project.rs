//! What the next server must know of the default project, and what this one was told of the last.
//!
//! A server that dies takes its active project with it: the server that takes over is in the one
//! that every server of the session starts in. So this server names another project in its slot,
//! where the launcher finds it, and a server that took over runs no call in its default project
//! until the agent has chosen one.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use super::{Agent, AgentInner};
use crate::error::RecoverableError;
use crate::launcher::took_over::{Moved, TookOver};
use crate::tools::rendezvous::Rendezvous;

#[derive(Default)]
pub(super) struct DefaultProject {
    kept: OnceLock<Kept>,
    /// What the launcher said, while the agent has not chosen a project since.
    lost: Mutex<Option<TookOver>>,
}

struct Kept {
    slot: Arc<parking_lot::Mutex<Rendezvous>>,
    /// The default project that a server started in place of this one gets.
    start_root: Option<PathBuf>,
}

impl Agent {
    /// Name the default project in `slot` from now on, while it is not `start_root`. The first
    /// call wins.
    pub(crate) fn keep_default_in(
        &self,
        slot: Arc<parking_lot::Mutex<Rendezvous>>,
        start_root: Option<PathBuf>,
    ) {
        let _ = self.default_project.kept.set(Kept { slot, start_root });
    }

    /// The default project was chosen: it is the one in `inner`. The caller holds the lock of
    /// `inner` from the change to the end of this call, so the slot cannot name an older choice,
    /// and does not await between the two, so a cancelled call cannot leave the slot behind.
    pub(super) fn default_chosen(&self, inner: &AgentInner) {
        *self.lost() = None;
        let ws = inner.default_workspace();
        let now = ws.and_then(|ws| ws.focused_project_root().ok());
        let ws_root = ws
            .filter(|ws| {
                now.as_deref()
                    .is_some_and(|focused| focused != ws.root.as_path())
            })
            .and_then(|ws| ws.root.to_str().map(str::to_string));
        self.note_moved(|start| {
            if now.as_deref() != start {
                let moved = moved_to(now.as_deref());
                let workspace = matches!(moved, Moved::To(_)).then_some(ws_root).flatten();
                (Some(moved), workspace)
            } else {
                (None, None)
            }
        });
    }

    /// Another server died and this one took over. The default project is lost when the agent had
    /// moved it: then [`Agent::lost_default`] refuses until one is chosen.
    pub(crate) async fn take_over_default(&self, word: &TookOver) {
        let inner = self.inner.read().await;
        *self.lost() = word.moved.is_some().then(|| word.clone());
        // If this server dies too, the next one is told the same.
        self.note_moved(|_| (word.moved.clone(), word.moved_workspace.clone()));
        drop(inner);
    }

    /// Whether the agent must choose the default project again.
    pub(crate) fn default_is_lost(&self) -> bool {
        self.lost().is_some()
    }

    /// Why a call in the default project is not run, while that project is lost.
    pub(crate) async fn lost_default(&self) -> Option<RecoverableError> {
        self.lost_default_for(false).await
    }

    /// [`Self::lost_default`], choosing the hint for a subagent (`workspace=`) or the main agent
    /// (`workspace(action="activate", ...)`).
    pub(crate) async fn lost_default_for(&self, is_subagent: bool) -> Option<RecoverableError> {
        let word = self.lost().clone()?;
        let now = self.project_root().await;
        let (error, way) = if is_subagent {
            word.subagent_refusal(now.as_deref())?
        } else {
            word.refusal(now.as_deref())?
        };
        Some(RecoverableError::with_hint(error, way))
    }

    /// Why activating a non-absolute path (bare id or relative path) or passing a non-absolute
    /// `workspace=` pin is refused while the default project is lost.
    pub(crate) async fn lost_default_non_absolute(
        &self,
        path: &str,
        is_subagent: bool,
        is_pin: bool,
    ) -> Option<RecoverableError> {
        let word = self.lost().clone()?;
        let now = self.project_root().await;
        let (error, way) =
            word.non_absolute_path_refusal(path, now.as_deref(), is_subagent, is_pin)?;
        Some(RecoverableError::with_hint(error, way))
    }

    /// If the lost default project was a non-root member of a workspace and `target_root` is that
    /// member's canonical root, returns the workspace root so activation restores the workspace
    /// with focus on the member rather than opening the member as a standalone project.
    pub(crate) fn lost_member_workspace(&self, target_root: &Path) -> Option<PathBuf> {
        let word = self.lost().clone()?;
        let Moved::To(was) = word.moved? else {
            return None;
        };
        let ws_str = word.moved_workspace?;
        let was_path = PathBuf::from(&was);
        let was_canonical = std::fs::canonicalize(&was_path).unwrap_or(was_path);
        if was_canonical != target_root {
            return None;
        }
        let ws_path = PathBuf::from(&ws_str);
        let ws_canonical = std::fs::canonicalize(&ws_path).unwrap_or(ws_path);
        (ws_canonical != target_root && ws_canonical.is_dir()).then_some(ws_canonical)
    }

    fn note_moved(&self, moved: impl FnOnce(Option<&Path>) -> (Option<Moved>, Option<String>)) {
        if let Some(Kept { slot, start_root }) = self.default_project.kept.get() {
            let (moved, workspace) = moved(start_root.as_deref());
            slot.lock().note_moved(moved, workspace);
        }
    }

    fn lost(&self) -> std::sync::MutexGuard<'_, Option<TookOver>> {
        self.default_project
            .lost
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
}

fn moved_to(root: Option<&Path>) -> Moved {
    root.map_or(Moved::NotKnown, Moved::to)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent in the project `a` with a member `sub`, its slot, and the folder of all.
    async fn kept() -> (
        tempfile::TempDir,
        Agent,
        impl Fn() -> (Option<Moved>, Option<String>),
    ) {
        let dir = tempfile::tempdir().unwrap();
        for (folder, name) in [("a", "a"), ("a/sub", "sub"), ("b", "b"), ("b/api", "api")] {
            let folder = dir.path().join(folder);
            std::fs::create_dir_all(folder.join("src")).unwrap();
            let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
            std::fs::write(folder.join("Cargo.toml"), manifest).unwrap();
        }
        let agent = Agent::new(Some(dir.path().join("a"))).await.unwrap();
        let slots = dir.path().join("servers");
        let slot = Rendezvous::publish(Some(slots.clone()), Some("s"));
        let start = agent.project_root().await;
        agent.keep_default_in(Arc::new(parking_lot::Mutex::new(slot)), start);
        let said = move || {
            let left = crate::tools::rendezvous::left_by(&slots, std::process::id()).unwrap();
            (left.moved, left.moved_workspace)
        };
        (dir, agent, said)
    }

    fn at(dir: &tempfile::TempDir, name: &str) -> Option<Moved> {
        let root = dir.path().join(name).canonicalize().unwrap();
        Some(Moved::to(&root))
    }

    fn ws_at(dir: &tempfile::TempDir, name: &str) -> Option<String> {
        Some(
            dir.path()
                .join(name)
                .canonicalize()
                .unwrap()
                .to_str()
                .unwrap()
                .to_string(),
        )
    }

    fn word(moved: Option<Moved>) -> TookOver {
        TookOver {
            died_at: 1_700_000_000,
            served_before: false,
            moved,
            moved_workspace: None,
        }
    }

    #[tokio::test]
    async fn each_way_to_move_the_default_project_is_in_the_slot() {
        let (dir, agent, said) = kept().await;
        assert_eq!(said(), (None, None));
        agent.activate(dir.path().join("b")).await.unwrap();
        assert_eq!(said(), (at(&dir, "b"), None));
        let id = |projects: Vec<crate::workspace::DiscoveredProject>, name: &str| {
            let is = |p: &&crate::workspace::DiscoveredProject| {
                p.relative_root == std::path::Path::new(name)
            };
            projects.iter().find(is).unwrap().id.clone()
        };
        let api = id(agent.discovered_projects().await, "api");
        agent.activate_within_workspace(&api).await.unwrap();
        assert_eq!(said(), (at(&dir, "b/api"), ws_at(&dir, "b")));

        agent.activate(dir.path().join("a")).await.unwrap();
        assert_eq!(said(), (None, None));
        let sub = id(agent.discovered_projects().await, "sub");
        let root = id(agent.discovered_projects().await, ".");
        // Loaded, then only looked at again: two ways through the same function.
        for _ in 0..2 {
            agent.activate_within_workspace(&sub).await.unwrap();
            assert_eq!(said(), (at(&dir, "a/sub"), ws_at(&dir, "a")));
            agent.activate_within_workspace(&root).await.unwrap();
            assert_eq!(said(), (None, None));
        }
        agent.switch_focus(&sub).await.unwrap();
        assert_eq!(said(), (at(&dir, "a/sub"), ws_at(&dir, "a")));
        agent.switch_focus(&root).await.unwrap();
        assert_eq!(said(), (None, None));
    }

    /// A pin and the root of a subagent leave the default project where it is.
    #[tokio::test]
    async fn what_does_not_move_the_default_project_is_not_in_the_slot() {
        let (dir, agent, said) = kept().await;
        let other = dir.path().join("b").canonicalize().unwrap();
        agent.ensure_resident(other.clone()).await.unwrap();
        agent.set_principal_root("s/agent-a", other).await;
        assert_eq!(said(), (None, None));
    }

    #[tokio::test]
    async fn a_lost_project_stays_in_the_slot_until_one_is_chosen() {
        for choice in ["a", "b"] {
            for moved in [Moved::To("/gone".into()), Moved::NotKnown] {
                let (dir, agent, said) = kept().await;
                agent.take_over_default(&word(Some(moved.clone()))).await;
                assert_eq!(said(), (Some(moved), None));
                assert!(agent.lost_default().await.is_some());
                let other = dir.path().join("b").canonicalize().unwrap();
                agent.set_principal_root("s/agent-a", other).await;
                assert!(agent.activate(dir.path().join("none")).await.is_err());
                assert!(agent.default_is_lost());

                agent.activate(dir.path().join(choice)).await.unwrap();
                assert!(agent.lost_default().await.is_none());
                let there = (choice == "b").then(|| at(&dir, "b")).flatten();
                assert_eq!(said(), (there, None));
            }
        }
    }

    #[tokio::test]
    async fn a_lost_workspace_member_is_preserved_in_the_slot_and_matched_by_path() {
        let (dir, agent, said) = kept().await;
        let b_root = dir.path().join("b").canonicalize().unwrap();
        let api_root = dir.path().join("b/api").canonicalize().unwrap();
        let took = TookOver {
            died_at: 1_700_000_000,
            served_before: false,
            moved: Some(Moved::to(&api_root)),
            moved_workspace: Some(b_root.to_str().unwrap().to_string()),
        };
        agent.take_over_default(&took).await;
        assert_eq!(said(), (at(&dir, "b/api"), ws_at(&dir, "b")));
        assert_eq!(agent.lost_member_workspace(&api_root), Some(b_root.clone()));
        assert_eq!(agent.lost_member_workspace(&b_root), None);
        assert_eq!(
            agent.lost_member_workspace(&dir.path().join("a").canonicalize().unwrap()),
            None
        );
    }

    #[tokio::test]
    async fn nothing_is_lost_when_the_project_had_not_moved() {
        let (_dir, agent, said) = kept().await;
        agent.take_over_default(&word(None)).await;
        assert!(!agent.default_is_lost());
        assert_eq!(said(), (None, None));
    }
}
