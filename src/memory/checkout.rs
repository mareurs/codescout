//! Which semantic memory points a checkout reads and writes.
//!
//! A regular checkout has one key, the project's name. A linked git worktree reads its own
//! points and the main checkout's, and its own point hides main's point of the same bucket and
//! title. It writes its own points under `<main>@<worktree>`, so a branch never changes main's
//! topics. A remembered fact has no file for git to carry back, so it goes to main.
//!
//! Several projects can share one store, and two of them can have the same name. The first checkout
//! that writes under a name owns it ([`NameOwners`]) and keeps the bare name as its key, so the
//! points of a name that only one project uses need no migration. Another checkout with that name
//! gets `<name>~<hash of its path>`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use uuid::Uuid;

use super::semantic_store::{MemoryFilter, MemoryOrder, SemanticMemoryStore};
use super::TOPIC_BUCKET;
use crate::retrieval::index_owner;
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

/// The records that say which checkout owns a name in a store that several projects share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameOwners {
    /// Owners of the memory names.
    pub memory: PathBuf,
    /// Owners of the code indexes (`retrieval::index_owner`). They decide a name that no memory
    /// write has taken yet, so a copy of a repository does not take the name of the original.
    pub index: Option<PathBuf>,
}

impl NameOwners {
    /// The records of the store that the project at `root` uses. `None` when no other project can
    /// use that store, and in test builds, which must not write into the user's directory.
    pub fn of_store_for(root: &Path) -> Option<Self> {
        use crate::retrieval::code_store::VectorBackend;
        use crate::retrieval::config::{resolve_sqlite_dir, RetrievalConfig};
        if cfg!(test) {
            return None;
        }
        Some(match VectorBackend::resolve() {
            VectorBackend::Qdrant => Self {
                memory: index_owner::memory_dir()?,
                index: index_owner::default_dir(),
            },
            VectorBackend::SqliteVec => {
                let used = RetrievalConfig::from_env_and_project(Some(root)).ok()?;
                Self {
                    memory: Self::beside_shared_sqlite(
                        &used.sqlite_dir,
                        &resolve_sqlite_dir(None, Some(root)).ok()?,
                    )?,
                    index: index_owner::dir_of_sqlite(&used.code_sqlite_dir, Some(root)),
                }
            }
        })
    }

    /// The records of the sqlite-vec directory `used`, or `None` when it is the `default` one, which
    /// lies inside the project. A split key there would hide the project's own points.
    fn beside_shared_sqlite(used: &Path, default: &Path) -> Option<PathBuf> {
        (used != default).then(|| used.join("memory-owners"))
    }
}

/// One directory that uses a name in a shared store: a main checkout, or a member in it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Holder {
    owners: NameOwners,
    dir: PathBuf,
    /// The project in this checkout: `dir`, or its twin in a linked worktree.
    here: PathBuf,
}

impl Holder {
    /// The other directory that owns `name`.
    fn other_owner(&self, name: &str) -> Option<PathBuf> {
        let in_main = |dir: PathBuf| main_twin(&dir).map_or(dir, |twin| canonical(&twin.path));
        let indexed = || index_owner::recorded_owner(self.owners.index.as_deref()?, name);
        // An index built in a member's directory of a linked worktree names that directory.
        let owner = index_owner::recorded_owner(&self.owners.memory, name)
            .or_else(|| indexed().map(in_main))?;
        (owner != self.dir).then_some(owner)
    }

    /// The key of the memories that this directory calls `name`.
    ///
    /// A split key stays when the owner of the name is gone, because the points are under it.
    fn key(&self, name: &str) -> String {
        let path = index_owner::hex_digest(self.dir.as_os_str().as_encoded_bytes());
        let split = format!("{name}~{}", &path[..8]);
        let has_split = index_owner::recorded_owner(&self.owners.memory, &split).is_some();
        if has_split || self.other_owner(name).is_some() {
            split
        } else {
            name.to_string()
        }
    }
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The keys of one project's semantic memories in one checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutKeys {
    /// This checkout's own points.
    pub own: String,
    /// The main checkout's points, in a linked worktree.
    pub main: Option<String>,
    /// What the main checkout calls the project: the key of its code index.
    pub name: String,
    holder: Option<Holder>,
}

impl CheckoutKeys {
    /// Keys in a store that no other project uses.
    pub fn unshared(own: impl Into<String>, main: Option<String>) -> Self {
        let own = own.into();
        Self {
            name: main.clone().unwrap_or_else(|| own.clone()),
            own,
            main,
            holder: None,
        }
    }

    /// The key of the main checkout's points.
    fn base(&self) -> &str {
        self.main.as_deref().unwrap_or(&self.own)
    }

    /// Take the name before a write. Reads do not, so a checkout that only looks leaves the name
    /// free.
    pub fn claim(&self) -> Result<()> {
        let Some(holder) = &self.holder else {
            return Ok(());
        };
        match index_owner::take(&holder.owners.memory, self.base(), &holder.dir) {
            None => Ok(()),
            Some(owner) => Err(crate::error::RecoverableError::with_hint(
                format!(
                    "another checkout, {}, took the memory name `{}` a moment ago, so the memory \
                     store was not changed. Repeat the call: this checkout then has a key of its own",
                    owner.display(),
                    self.base()
                ),
                "Repeat the call.",
            )
            .into()),
        }
    }

    /// What `store` holds under the bare name from before this project got a key of its own, until
    /// [`Self::set_copied`]. Topics are left out: their files are the truth. The points do not say
    /// which of the two projects wrote them.
    pub async fn uncopied_facts(
        &self,
        store: &dyn SemanticMemoryStore,
    ) -> Result<Vec<SemanticMemory>> {
        let Some(holder) = self.holder.as_ref().filter(|_| self.base() != self.name) else {
            return Ok(Vec::new());
        };
        if self.copied_marker(holder).exists() {
            return Ok(Vec::new());
        }
        let split_at = index_owner::taken_at(&holder.owners.memory, &self.name);
        let before_split = |memory: &SemanticMemory| match (split_at, epoch_secs(memory)) {
            (Some(split), Some(written)) => written < split,
            _ => true,
        };
        let hits = store.list(&self.name, MemoryFilter::default()).await?;
        Ok(hits
            .into_iter()
            .map(|hit| hit.memory)
            .filter(|memory| memory.bucket != TOPIC_BUCKET && before_split(memory))
            .collect())
    }

    /// Remember that the facts were copied, so that a later run does not bring back a forgotten one.
    pub fn set_copied(&self) {
        let Some(holder) = self.holder.as_ref().filter(|_| self.base() != self.name) else {
            return;
        };
        let marker = self.copied_marker(holder);
        if let Err(e) = std::fs::write(&marker, "") {
            tracing::warn!(marker = %marker.display(), error = %e, "copied facts not recorded");
        }
    }

    fn copied_marker(&self, holder: &Holder) -> PathBuf {
        index_owner::record_path(&holder.owners.memory, self.base()).with_extension("copied")
    }
}

/// When `memory` was written, in epoch seconds: the memory tool stores them as digits, the migration
/// as RFC 3339.
fn epoch_secs(memory: &SemanticMemory) -> Option<i64> {
    let raw = &memory.created_at;
    raw.parse().ok().or_else(|| {
        chrono::DateTime::parse_from_rfc3339(raw)
            .ok()
            .map(|t| t.timestamp())
    })
}

/// The keys of the project at `project_root`, which this checkout's settings call `name`, in the
/// store whose names `owners` records.
pub fn checkout_keys(
    project_root: &Path,
    name: String,
    owners: Option<NameOwners>,
) -> CheckoutKeys {
    let twin = main_twin(project_root);
    let name = match &twin {
        // Main's configured name: a worktree has no `project.toml` to hold it. The same
        // derivation as the code index.
        Some(twin) if twin.is_root => {
            crate::retrieval::sync::worktree_ids(&twin.path, &twin.worktree).0
        }
        // A workspace member is keyed by its id, which both checkouts share.
        _ => name,
    };
    let holder = owners.map(|owners| Holder {
        owners,
        dir: canonical(twin.as_ref().map_or(project_root, |twin| &twin.path)),
        here: canonical(project_root),
    });
    let base = holder
        .as_ref()
        .map_or_else(|| name.clone(), |holder| holder.key(&name));
    let (own, main) = match twin {
        None => (base, None),
        Some(twin) => {
            let worktree = crate::retrieval::sync::worktree_key(&twin.worktree);
            let own = crate::retrieval::sync::delta_project_id(&base, &worktree);
            (own, Some(base))
        }
    };
    CheckoutKeys {
        own,
        main,
        name,
        holder,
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
    keys: CheckoutKeys,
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
            .clone()
            .zip(main_store)
            .map(|(key, store)| Layer { key, store });
        Self {
            own: Layer {
                key: keys.own.clone(),
                store: own_store,
            },
            main,
            keys,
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
        self.keys.claim()?;
        memory.project_id = layer.key.clone();
        layer.store.upsert(&memory, dense).await?;
        Ok(in_main.then(|| layer.key.clone()))
    }

    /// The topics that this checkout's store holds under `key`.
    async fn titles(&self, key: &str) -> Result<HashSet<String>> {
        let filter = MemoryFilter {
            bucket: Some(TOPIC_BUCKET.into()),
            ..Default::default()
        };
        let hits = self.own.store.list(key, filter).await?;
        Ok(hits.into_iter().map(|h| h.memory.title).collect())
    }

    /// What a reader must know after this project got a key of its own: which of its points are still
    /// under the old one, and the command for each. `topics` are the topics that have a file here: a
    /// point under the old key with another title is the other project's.
    pub async fn split_note(&self, topics: &[String]) -> Result<Option<String>> {
        let keys = &self.keys;
        let (base, name) = (keys.base(), &keys.name);
        let Some(holder) = keys.holder.as_ref().filter(|_| base != name) else {
            return Ok(None);
        };
        let mut parts = Vec::new();
        let base_store = &self.main.as_ref().unwrap_or(&self.own).store;
        let facts = keys.uncopied_facts(base_store.as_ref()).await?.len();
        if facts > 0 {
            parts.push(format!(
                "{facts} fact(s) remembered under `{name}` before are not copied, and some can be the \
                 other project's: read `copied` and `preferences_not_copied` of `codescout \
                 migrate-memories --in-place --dry-run --project {}`, then run it without \
                 `--dry-run` and forget the wrong ones.",
                holder.dir.display()
            ));
        }
        let old = format!("{name}{}", &keys.own[base.len()..]);
        let filed = self.titles(&old).await?;
        let own = self.titles(&keys.own).await?;
        let left = |topic: &&String| filed.contains(*topic) && !own.contains(*topic);
        let left = topics.iter().filter(left).count();
        if left > 0 {
            parts.push(format!(
                "{left} topic(s) are still under `{old}`: `codescout migrate-memories --in-place \
                 --project {}` stores them again from their files.",
                holder.here.display()
            ));
        }
        if parts.is_empty() {
            return Ok(None);
        }
        let owner = holder.other_owner(name);
        let owner = owner.map_or(String::new(), |dir| format!(", {},", dir.display()));
        Ok(Some(format!(
            "Another project{owner} has the memory name `{name}`, so this one uses `{base}`. {}",
            parts.join(" ")
        )))
    }

    /// Delete the point `id`. In a worktree, main's remembered facts can be forgotten and
    /// main's topics cannot. The point of another project is left alone.
    pub async fn forget(&self, id: Uuid) -> Result<()> {
        // Find the point first: the Qdrant store deletes by id alone, whatever key it is given.
        let own = self
            .own
            .store
            .list(&self.own.key, MemoryFilter::default())
            .await?;
        if own.iter().any(|h| h.id == id) {
            self.keys.claim()?;
            return self.own.store.delete(&self.own.key, id).await;
        }
        let Some(main) = &self.main else {
            return Ok(());
        };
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
            Some(_) => {
                self.keys.claim()?;
                main.store.delete(&main.key, id).await
            }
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
        CheckoutKeys::unshared(own, main.map(str::to_string))
    }

    #[test]
    fn a_member_of_a_worktree_keeps_its_id_in_both_keys() {
        let (_dir, _main, wt) = layout();

        let got = checkout_keys(&wt.join("crates/member"), "member".into(), None);

        assert_eq!(got, keys("member@wtname", Some("member")));
    }

    #[test]
    fn a_main_checkout_and_a_submodule_keep_their_own_name() {
        let (dir, main, _wt) = layout();
        assert_eq!(
            checkout_keys(&main, "proj".into(), None),
            keys("proj", None)
        );

        let sub = dir.path().join("super/sub");
        std::fs::create_dir_all(&sub).unwrap();
        let modules = dir.path().join("super/.git/modules/sub");
        std::fs::create_dir_all(&modules).unwrap();
        std::fs::write(sub.join(".git"), format!("gitdir: {}\n", modules.display())).unwrap();
        assert_eq!(checkout_keys(&sub, "sub".into(), None), keys("sub", None));
    }

    /// A second directory `<tmp>/other` with the name of the project in [`layout`].
    fn other(dir: &tempfile::TempDir) -> PathBuf {
        let other = dir.path().join("other");
        std::fs::create_dir_all(other.join("crates/member")).unwrap();
        other
    }

    fn owners(dir: &tempfile::TempDir) -> NameOwners {
        NameOwners {
            memory: dir.path().join("memory-owners"),
            index: Some(dir.path().join("index-owners")),
        }
    }

    fn split(name: &str, path: &Path) -> String {
        let digest = index_owner::hex_digest(canonical(path).as_os_str().as_encoded_bytes());
        format!("{name}~{}", &digest[..8])
    }

    /// Both checkouts of the second project use its split key: main as it is, the worktree as the
    /// base of its own.
    #[test]
    fn a_linked_worktree_of_the_second_project_builds_on_its_split_key() {
        let (dir, main, wt) = layout();
        std::fs::create_dir_all(main.join("crates/member")).unwrap();
        let other = other(&dir);
        for (inside, name) in [("", "proj"), ("crates/member", "member")] {
            let keys_of =
                |root: &Path| checkout_keys(&root.join(inside), name.into(), Some(owners(&dir)));
            keys_of(&other).claim().unwrap();

            let base = split(name, &main.join(inside));
            let (in_main, in_wt) = (keys_of(&main), keys_of(&wt));
            assert_eq!((&in_main.own, &in_main.main), (&base, &None));
            assert_eq!(in_wt.own, format!("{base}@wtname"));
            assert_eq!(in_wt.main, Some(base));
            // The code index keeps the bare name.
            assert_eq!((in_main.name.as_str(), in_wt.name.as_str()), (name, name));
        }
    }

    /// A write from a linked worktree takes the name for the main checkout, for a member too.
    #[test]
    fn a_worktree_takes_the_name_for_its_main_checkout() {
        let (dir, main, wt) = layout();
        std::fs::create_dir_all(main.join("crates/member")).unwrap();
        for (inside, name) in [("", "proj"), ("crates/member", "member")] {
            let keys_of =
                |root: &Path| checkout_keys(&root.join(inside), name.into(), Some(owners(&dir)));
            keys_of(&wt).claim().unwrap();

            assert_eq!(keys_of(&main).own, name);
            assert_eq!(keys_of(&wt).own, format!("{name}@wtname"));
            assert_eq!(
                keys_of(&other(&dir)).own,
                split(name, &other(&dir).join(inside))
            );
        }
    }

    /// Would fail if: a split project went back to the bare name when the owner is deleted, and so
    /// lost its points from view.
    #[test]
    fn a_split_key_stays_when_the_owner_is_gone() {
        let (dir, main, _wt) = layout();
        let other = other(&dir);
        let keys_of = |root: &Path| checkout_keys(root, "proj".into(), Some(owners(&dir)));
        keys_of(&other).claim().unwrap();
        keys_of(&main).claim().unwrap();
        std::fs::remove_dir_all(&other).unwrap();
        assert_eq!(keys_of(&main).own, split("proj", &main));

        // A project that wrote nothing under a split key takes the free name.
        let third = dir.path().join("third");
        std::fs::create_dir_all(&third).unwrap();
        assert_eq!(keys_of(&third).own, "proj");
    }

    /// A copy of a repository that writes first does not take the name of the original, which owns
    /// the index. An index built in a worktree's member directory counts for main's member.
    #[test]
    fn the_owner_of_the_code_index_owns_a_name_that_no_memory_took() {
        let (dir, main, wt) = layout();
        let member = main.join("crates/member");
        std::fs::create_dir_all(&member).unwrap();
        let other = other(&dir);
        let index = owners(&dir).index.unwrap();
        index_owner::claim(&index, "proj", &main).unwrap();
        index_owner::claim(&index, "member", &wt.join("crates/member")).unwrap();
        let key = |root: &Path, name: &str| {
            let keys = checkout_keys(root, name.into(), Some(owners(&dir)));
            keys.claim().unwrap();
            keys.own
        };

        assert_eq!(key(&other, "proj"), split("proj", &other));
        assert_eq!(key(&main, "proj"), "proj");
        assert_eq!(key(&member, "member"), "member");
    }

    /// Main has migrated, and the topics of its worktree are still under `<name>@<worktree>`.
    #[tokio::test]
    async fn a_worktree_with_topics_under_the_old_key_is_told_to_migrate_them() {
        let (dir, main, wt) = layout();
        let keys_of = |root: &Path| checkout_keys(root, "proj".into(), Some(owners(&dir)));
        keys_of(&other(&dir)).claim().unwrap();
        keys_of(&main).claim().unwrap();
        keys_of(&main).set_copied();
        let store = Arc::new(InMemorySemanticMemoryStore::new());
        for title in ["t", "u", "no-file"] {
            let old = point("proj@wtname", title, "branch text");
            store.upsert(&old, &[1.0]).await.unwrap();
        }
        let files = ["t".to_string(), "u".to_string()];
        let view =
            |root: &Path| CheckoutMemory::new(keys_of(root), store.clone(), Some(store.clone()));

        assert_eq!(view(&main).split_note(&files).await.unwrap(), None);
        let note = view(&wt).split_note(&files).await.unwrap().unwrap();
        assert!(note.contains("2 topic(s)"), "{note}");
        let path = canonical(&wt);
        assert!(
            note.contains(&format!("--project {}`", path.display())),
            "{note}"
        );

        for (title, left) in [("t", true), ("u", false)] {
            let new = point(&keys_of(&wt).own, title, "branch text");
            store.upsert(&new, &[1.0]).await.unwrap();
            let note = view(&wt).split_note(&files).await.unwrap();
            assert_eq!(note.is_some(), left, "after {title}: {note:?}");
        }
    }

    /// Two checkouts read the free name, and one writes first: the other must not write there too.
    #[test]
    fn a_name_taken_since_the_keys_were_read_refuses_the_write() {
        let (dir, main, _wt) = layout();
        let keys_of = |root: &Path| checkout_keys(root, "proj".into(), Some(owners(&dir)));
        let (first, second) = (keys_of(&main), keys_of(&other(&dir)));
        first.claim().unwrap();

        let refused = second.claim().unwrap_err().to_string();

        assert!(refused.contains("Repeat the call"), "{refused}");
        keys_of(&other(&dir)).claim().unwrap();
    }

    /// The default sqlite-vec directory lies in the project, so its points need no other key. A
    /// directory that several projects use holds the records of its own names.
    #[test]
    fn only_a_shared_sqlite_directory_has_name_records() {
        let default = Path::new("/p/.codescout/embeddings");
        assert_eq!(NameOwners::beside_shared_sqlite(default, default), None);
        assert_eq!(
            NameOwners::beside_shared_sqlite(Path::new("/shared"), default),
            Some(PathBuf::from("/shared/memory-owners"))
        );
    }

    #[tokio::test]
    async fn two_projects_of_one_name_are_apart_in_a_shared_sqlite_directory() {
        use crate::memory::sqlite_semantic_store::SqliteVecSemanticMemoryStore;
        let (dir, main, _wt) = layout();
        let other = other(&dir);
        let shared = dir.path().join("shared");
        let owners = NameOwners {
            memory: shared.join("memory-owners"),
            index: None,
        };
        let view = |root: &Path| {
            let keys = checkout_keys(root, "proj".into(), Some(owners.clone()));
            let store = Arc::new(SqliteVecSemanticMemoryStore::at(shared.clone()));
            CheckoutMemory::new(keys, store, None)
        };
        let vector = [1.0_f32, 0.0];
        for (root, text) in [(&main, "of main"), (&other, "of other")] {
            let fact = point("", "t", text);
            view(root).remember(fact, &vector).await.unwrap();
        }
        for (root, text) in [(&main, "of main"), (&other, "of other")] {
            let hits = view(root).search(&vector, 9, None).await.unwrap();
            let texts: Vec<_> = hits.iter().map(|h| h.memory.content.as_str()).collect();
            assert_eq!(texts, [text]);
        }
    }

    /// The Qdrant store deletes by id alone. An id read before the split can name a point that is
    /// now the other project's.
    #[tokio::test]
    async fn forget_leaves_the_point_of_another_project() {
        struct DeletesById(InMemorySemanticMemoryStore);
        #[async_trait::async_trait]
        impl SemanticMemoryStore for DeletesById {
            async fn upsert(&self, m: &SemanticMemory, dense: &[f32]) -> Result<()> {
                self.0.upsert(m, dense).await
            }
            async fn search(
                &self,
                key: &str,
                query: &[f32],
                top_n: usize,
                bucket: Option<&str>,
            ) -> Result<Vec<MemoryHit>> {
                self.0.search(key, query, top_n, bucket).await
            }
            async fn delete(&self, _key: &str, id: Uuid) -> Result<()> {
                self.0.delete("p", id).await?;
                self.0.delete("p~1", id).await
            }
            async fn list(&self, key: &str, filter: MemoryFilter) -> Result<Vec<MemoryHit>> {
                self.0.list(key, filter).await
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
        }
        let store = Arc::new(DeletesById(InMemorySemanticMemoryStore::new()));
        let (theirs, ours) = (point("p", "t", "theirs"), point("p~1", "t", "ours"));
        for memory in [&theirs, &ours] {
            store.upsert(memory, &[1.0]).await.unwrap();
        }
        let memory = CheckoutMemory::new(keys("p~1", None), store.clone(), None);

        memory.forget(theirs.point_id()).await.unwrap();
        memory.forget(ours.point_id()).await.unwrap();

        let left = |key| store.list(key, MemoryFilter::default());
        assert_eq!(left("p").await.unwrap().len(), 1);
        assert_eq!(left("p~1").await.unwrap().len(), 0);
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
