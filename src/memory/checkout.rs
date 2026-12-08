//! Which semantic memory points a checkout reads and writes.
//!
//! A regular checkout has one key, the project's name. A linked git worktree reads its own
//! points and the main checkout's, and its own point hides main's point of the same bucket and
//! title. It writes its own points under `<main>@<worktree>`, so a branch never changes main's
//! topics. A remembered fact has no file for git to carry back, so it goes to main.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use uuid::Uuid;

use super::semantic_store::{MemoryFilter, MemoryOrder, SemanticMemoryStore};
use super::TOPIC_BUCKET;
use crate::retrieval::memory::MemoryHit;
use crate::retrieval::memory_payload::SemanticMemory;

/// `path` inside a linked git worktree.
pub struct MainTwin {
    /// The worktree's root.
    pub worktree: PathBuf,
    /// `path` is the worktree's root.
    pub is_root: bool,
    /// The same path in the main checkout.
    pub path: PathBuf,
}

/// The main checkout's twin of `path`, or `None` when `path` is not in a linked worktree.
pub fn main_twin(path: &Path) -> Option<MainTwin> {
    use crate::util::path_security::{is_linked_worktree, worktree_main_root};
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // The nearest `.git` decides: a submodule or a nested repository is its own checkout.
    let worktree = path
        .ancestors()
        .find(|dir| dir.join(".git").symlink_metadata().is_ok())?;
    if !is_linked_worktree(worktree) {
        return None;
    }
    let relative = path.strip_prefix(worktree).ok()?;
    let main = worktree_main_root(worktree)?;
    Some(MainTwin {
        worktree: worktree.to_path_buf(),
        is_root: relative.as_os_str().is_empty(),
        path: main.join(relative),
    })
}

/// The keys of one project's semantic memories in one checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutKeys {
    /// This checkout's own points.
    pub own: String,
    /// The main checkout's points, in a linked worktree.
    pub main: Option<String>,
}

/// The keys of the project at `project_root`, which this checkout's settings call `name`.
pub fn checkout_keys(project_root: &Path, name: String) -> CheckoutKeys {
    let Some(twin) = main_twin(project_root) else {
        return CheckoutKeys {
            own: name,
            main: None,
        };
    };
    if twin.is_root {
        // Main's configured name: a worktree has no `project.toml` to hold it. The same
        // derivation as the code index.
        let (main, own) = crate::retrieval::sync::worktree_ids(&twin.path, &twin.worktree);
        return CheckoutKeys {
            own,
            main: Some(main),
        };
    }
    // A workspace member is keyed by its id, which both checkouts share.
    let own = crate::retrieval::sync::delta_project_id(
        &name,
        &crate::retrieval::sync::worktree_key(&twin.worktree),
    );
    CheckoutKeys {
        own,
        main: Some(name),
    }
}

/// One key and the store that holds it.
struct Layer {
    key: String,
    store: Arc<dyn SemanticMemoryStore>,
}

/// The semantic memories one checkout works with.
pub struct CheckoutMemory {
    own: Layer,
    main: Option<Layer>,
}

/// What makes two points "the same memory" across checkouts.
fn slot(hit: &MemoryHit) -> (String, String) {
    (hit.memory.bucket.clone(), hit.memory.title.clone())
}

impl CheckoutMemory {
    /// `main_store` holds `keys.main`; it is unused when the checkout has no main.
    pub fn new(
        keys: CheckoutKeys,
        own_store: Arc<dyn SemanticMemoryStore>,
        main_store: Option<Arc<dyn SemanticMemoryStore>>,
    ) -> Self {
        let main = keys
            .main
            .zip(main_store)
            .map(|(key, store)| Layer { key, store });
        Self {
            own: Layer {
                key: keys.own,
                store: own_store,
            },
            main,
        }
    }

    /// The slots this checkout holds itself, which hide main's.
    async fn own_slots(&self, bucket: Option<&str>) -> Result<HashSet<(String, String)>> {
        let filter = MemoryFilter {
            bucket: bucket.map(str::to_string),
            ..Default::default()
        };
        let hits = self.own.store.list(&self.own.key, filter).await?;
        Ok(hits.iter().map(slot).collect())
    }

    /// The nearest `top_n` memories this checkout sees.
    pub async fn search(
        &self,
        query: &[f32],
        top_n: usize,
        bucket: Option<&str>,
    ) -> Result<Vec<MemoryHit>> {
        let mut hits = self
            .own
            .store
            .search(&self.own.key, query, top_n, bucket)
            .await?;
        let Some(main) = &self.main else {
            return Ok(hits);
        };
        // Every own slot, not only the ones among the hits: an own copy that ranks below the
        // page still hides main's.
        let hidden = self.own_slots(bucket).await?;
        // Overfetch by the number that can be hidden, so the page can still fill.
        let inherited = main
            .store
            .search(&main.key, query, top_n.saturating_add(hidden.len()), bucket)
            .await?;
        hits.extend(inherited.into_iter().filter(|h| !hidden.contains(&slot(h))));
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits.truncate(top_n);
        Ok(hits)
    }

    /// Every memory this checkout sees, filtered, ordered and capped as `filter` says.
    pub async fn list(&self, filter: MemoryFilter) -> Result<Vec<MemoryHit>> {
        let Some(main) = &self.main else {
            return self.own.store.list(&self.own.key, filter).await;
        };
        let uncapped = MemoryFilter {
            limit: None,
            ..filter.clone()
        };
        let mut hits = self.own.store.list(&self.own.key, uncapped.clone()).await?;
        let hidden = self.own_slots(filter.bucket.as_deref()).await?;
        let inherited = main.store.list(&main.key, uncapped).await?;
        hits.extend(inherited.into_iter().filter(|h| !hidden.contains(&slot(h))));
        if filter.order_by == MemoryOrder::UpdatedAtDesc {
            hits.sort_by(|a, b| b.memory.updated_at.cmp(&a.memory.updated_at));
        }
        if let Some(n) = filter.limit {
            hits.truncate(n);
        }
        Ok(hits)
    }

    /// Store a remembered fact, in main when this is a linked worktree. The topic bucket
    /// mirrors this checkout's files, so it stays here. Returns main's key when the fact
    /// went there.
    pub async fn remember(
        &self,
        mut memory: SemanticMemory,
        dense: &[f32],
    ) -> Result<Option<String>> {
        let (layer, in_main) = match &self.main {
            Some(main) if memory.bucket != TOPIC_BUCKET => (main, true),
            _ => (&self.own, false),
        };
        memory.project_id = layer.key.clone();
        layer.store.upsert(&memory, dense).await?;
        Ok(in_main.then(|| layer.key.clone()))
    }

    /// Delete the point `id`. In a worktree, main's remembered facts can be forgotten and
    /// main's topics cannot.
    pub async fn forget(&self, id: Uuid) -> Result<()> {
        let Some(main) = &self.main else {
            return self.own.store.delete(&self.own.key, id).await;
        };
        // Find the point first: the Qdrant store deletes by id alone, whatever key it is given.
        let own = self
            .own
            .store
            .list(&self.own.key, MemoryFilter::default())
            .await?;
        if own.iter().any(|h| h.id == id) {
            return self.own.store.delete(&self.own.key, id).await;
        }
        let inherited = main.store.list(&main.key, MemoryFilter::default()).await?;
        match inherited.into_iter().find(|h| h.id == id) {
            Some(hit) if hit.memory.bucket == TOPIC_BUCKET => {
                Err(crate::error::RecoverableError::with_hint(
                    format!(
                        "'{}' is a memory topic of the main checkout (`{}`), not of this worktree",
                        hit.memory.title, main.key
                    ),
                    "A worktree does not remove the main checkout's topics. Delete it there, or \
                     write the topic here to hide it.",
                )
                .into())
            }
            Some(_) => main.store.delete(&main.key, id).await,
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;

    fn point(key: &str, title: &str, content: &str) -> SemanticMemory {
        SemanticMemory {
            project_id: key.into(),
            bucket: TOPIC_BUCKET.into(),
            title: title.into(),
            content: content.into(),
            anchors: Vec::new(),
            created_at: "0".into(),
            updated_at: "0".into(),
        }
    }

    /// `<tmp>/proj` with a linked worktree `<tmp>/wt` (git name `wtname`).
    fn layout() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("proj");
        let wt = dir.path().join("wt");
        let meta = main.join(".git/worktrees/wtname");
        std::fs::create_dir_all(&meta).unwrap();
        std::fs::create_dir_all(wt.join("crates/member")).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
        (dir, main, wt)
    }

    fn keys(own: &str, main: Option<&str>) -> CheckoutKeys {
        CheckoutKeys {
            own: own.into(),
            main: main.map(str::to_string),
        }
    }

    #[test]
    fn a_member_of_a_worktree_keeps_its_id_in_both_keys() {
        let (_dir, _main, wt) = layout();

        let got = checkout_keys(&wt.join("crates/member"), "member".into());

        assert_eq!(got, keys("member@wtname", Some("member")));
    }

    #[test]
    fn a_main_checkout_and_a_submodule_keep_their_own_name() {
        let (dir, main, _wt) = layout();
        assert_eq!(checkout_keys(&main, "proj".into()), keys("proj", None));

        let sub = dir.path().join("super/sub");
        std::fs::create_dir_all(&sub).unwrap();
        let modules = dir.path().join("super/.git/modules/sub");
        std::fs::create_dir_all(&modules).unwrap();
        std::fs::write(sub.join(".git"), format!("gitdir: {}\n", modules.display())).unwrap();
        assert_eq!(checkout_keys(&sub, "sub".into()), keys("sub", None));
    }

    /// Would fail if: main were hidden only by own *hits*, or main were fetched without the
    /// overfetch for the points that get hidden.
    #[tokio::test]
    async fn a_low_ranked_own_copy_still_hides_mains_and_the_page_still_fills() {
        let store = Arc::new(InMemorySemanticMemoryStore::new());
        let near = [1.0_f32, 0.0];
        let middle = [1.0_f32, 1.0];
        let far = [0.0_f32, 1.0];
        for (key, title, content, vector) in [
            ("p@w", "other", "own other", middle),
            ("p@w", "gotchas", "own gotchas", far),
            ("p", "gotchas", "main gotchas", near),
            ("p", "second", "main second", [2.0, 1.0]),
        ] {
            store
                .upsert(&point(key, title, content), &vector)
                .await
                .unwrap();
        }
        let memory =
            CheckoutMemory::new(keys("p@w", Some("p")), store.clone(), Some(store.clone()));

        let hits = memory.search(&near, 1, None).await.unwrap();

        let contents: Vec<&str> = hits.iter().map(|h| h.memory.content.as_str()).collect();
        assert_eq!(contents, vec!["main second"]);
    }
}
