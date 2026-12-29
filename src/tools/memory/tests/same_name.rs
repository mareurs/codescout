//! Two projects with one name on one machine: a standalone repository and a member of an unrelated
//! workspace, over one store, as Qdrant is.
//! docs/boxes/quality/bugs/2026-12-29-two-projects-with-the-same-id-share-their-memory-points-a.md

use super::*;
use crate::memory::checkout::{checkout_keys, CheckoutKeys, NameOwners};
use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
use crate::migrate::memories::{refresh_memories_in_place, MigrationEmbedder, MigrationReport};
use crate::retrieval::embedder::DenseEmbedder;
use crate::retrieval::memory_payload::SemanticMemory;
use std::path::Path;

const NAME: &str = "svc";
const VECTOR: [f32; 8] = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

struct Machine {
    dir: tempfile::TempDir,
    store: Arc<InMemorySemanticMemoryStore>,
    /// The repository `svc`.
    a: PathBuf,
    /// The member `svc` of the workspace `home`.
    b: PathBuf,
}

/// The url is never contacted; it lets `codescout index --verify` build its client.
fn project_toml(name: &str) -> String {
    format!(
        "[project]\nname = \"{name}\"\nlanguages = [\"markdown\"]\n\n\
         [embeddings]\nmodel = \"fixture-model\"\nurl = \"http://127.0.0.1:9/v1\"\n"
    )
}

impl Machine {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let (a, home) = (dir.path().join("a"), dir.path().join("home"));
        let b = home.join("svc");
        for root in [&a, &home, &b] {
            std::fs::create_dir_all(root.join(".codescout")).unwrap();
        }
        std::fs::write(a.join(".codescout/project.toml"), project_toml(NAME)).unwrap();
        std::fs::write(home.join(".codescout/project.toml"), project_toml("home")).unwrap();
        std::fs::write(b.join(".codescout/project.toml"), project_toml(NAME)).unwrap();
        std::fs::write(
            crate::config::workspace::workspace_config_path(&home),
            "[workspace]\nname = \"home\"\n\n[[project]]\nid = \"svc\"\nroot = \"svc\"\n",
        )
        .unwrap();
        Self {
            dir,
            store: Arc::new(InMemorySemanticMemoryStore::new()),
            a,
            b,
        }
    }

    fn owners(&self) -> NameOwners {
        NameOwners {
            memory: self.dir.path().join("owners"),
            index: None,
        }
    }

    fn keys(&self, root: &Path) -> CheckoutKeys {
        checkout_keys(root, NAME.into(), Some(self.owners()))
    }

    async fn ctx(&self, root: &Path) -> ToolContext {
        let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
        agent.set_code_search_for_test(
            Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
        );
        agent
            .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
            .map_err(|_| ())
            .unwrap();
        agent
            .set_semantic_memory_store_for_test(self.store.clone() as Arc<dyn SemanticMemoryStore>)
            .map_err(|_| ())
            .unwrap();
        agent.memory_name_owners.set(self.owners()).unwrap();
        ToolContext {
            agent,
            lsp: lsp(),
            output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: None,
        }
    }

    async fn call(&self, root: &Path, input: Value) -> Value {
        Memory.call(input, &self.ctx(root).await).await.unwrap()
    }

    async fn write(&self, root: &Path, topic: &str, text: &str) {
        let input = json!({ "action": "write", "topic": topic, "content": text });
        self.call(root, input).await;
    }

    async fn recall(&self, root: &Path) -> (Vec<String>, Value) {
        let input = json!({ "action": "read", "query": "anything", "limit": 50 });
        let answer = self.call(root, input).await;
        let mut texts: Vec<String> = answer["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["content"].as_str().unwrap().to_string())
            .collect();
        texts.sort();
        (texts, answer)
    }

    /// A point that a codescout without owner records wrote.
    async fn seed(&self, bucket: &str, title: &str, text: &str, created_at: &str) {
        let memory = SemanticMemory {
            project_id: NAME.into(),
            bucket: bucket.into(),
            title: title.into(),
            content: text.into(),
            anchors: Vec::new(),
            created_at: created_at.into(),
            updated_at: created_at.into(),
        };
        self.store.upsert(&memory, &VECTOR).await.unwrap();
    }

    async fn under(&self, key: &str) -> Vec<(String, String)> {
        let hits = self.store.list(key, MemoryFilter::default()).await.unwrap();
        let mut rows: Vec<_> = hits
            .into_iter()
            .map(|h| (h.memory.title, h.memory.content))
            .collect();
        rows.sort();
        rows
    }

    async fn migrate(&self, root: &Path, dry_run: bool) -> MigrationReport {
        let keys = self.keys(root);
        refresh_memories_in_place(root, self.store.as_ref(), &Fixed, &keys, dry_run)
            .await
            .unwrap()
    }
}

struct Fixed;

#[async_trait::async_trait]
impl MigrationEmbedder for Fixed {
    async fn embed(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
        Ok(VECTOR.to_vec())
    }
}

fn row(title: &str, text: &str) -> (String, String) {
    (title.into(), text.into())
}

#[tokio::test]
async fn each_project_reads_its_own_text_of_a_shared_title() {
    let m = Machine::new();
    m.write(&m.a, "gotchas", "text of a").await;
    m.write(&m.b, "gotchas", "text of b").await;

    assert_eq!(m.recall(&m.a).await.0, ["text of a"]);
    assert_eq!(m.recall(&m.b).await.0, ["text of b"]);

    // A remembered fact takes the same way.
    let fact = |text| json!({ "action": "remember", "title": "t", "content": text });
    m.call(&m.b, fact("fact of b")).await;
    m.call(&m.a, fact("fact of a")).await;
    assert_eq!(m.recall(&m.a).await.0, ["fact of a", "text of a"]);
    assert_eq!(m.recall(&m.b).await.0, ["fact of b", "text of b"]);

    let delete = json!({ "action": "delete", "topic": "gotchas" });
    m.call(&m.b, delete).await;
    assert_eq!(m.recall(&m.a).await.0, ["fact of a", "text of a"]);
}

/// The points of a name that one project uses are read under the key they have, with no migration.
#[tokio::test]
async fn a_name_with_one_project_keeps_its_points_and_its_key() {
    let m = Machine::new();
    m.seed("structured", "gotchas", "old topic", "0000000100")
        .await;
    m.seed("preferences", "tone", "be brief", "0000000100")
        .await;

    let (texts, answer) = m.recall(&m.a).await;
    assert_eq!(texts, ["be brief", "old topic"]);
    assert!(answer.get("name_conflict").is_none(), "{answer}");
    m.write(&m.a, "added", "new topic").await;

    assert_eq!(m.keys(&m.a).own, NAME);
    assert_eq!(m.under(NAME).await.len(), 3);
}

/// A new project whose name another one has holds nothing from before, so its answers carry no note.
#[tokio::test]
async fn a_project_with_nothing_to_copy_gets_no_note() {
    let m = Machine::new();
    m.write(&m.a, "gotchas", "text of a").await;

    let (texts, answer) = m.recall(&m.b).await;

    assert_eq!(texts, Vec::<String>::new());
    assert!(answer.get("name_conflict").is_none(), "{answer}");
}

/// The topics of `b` were stored before `a` took the name. A read must not be empty without a reason.
#[tokio::test]
async fn a_project_whose_topics_are_under_the_old_key_is_told_so() {
    let m = Machine::new();
    m.write(&m.b, "gotchas", "text of b").await;
    // The state that a codescout without owner records left behind.
    std::fs::remove_dir_all(m.owners().memory).unwrap();
    m.write(&m.a, "only-a", "text of a").await;

    let (texts, answer) = m.recall(&m.b).await;
    assert_eq!(texts, Vec::<String>::new());
    let note = answer["name_conflict"].as_str().unwrap();
    assert!(note.contains("1 topic(s)"), "{note}");

    m.migrate(&m.b, false).await;
    let (texts, answer) = m.recall(&m.b).await;
    assert_eq!(texts, ["text of b"]);
    assert!(answer.get("name_conflict").is_none(), "{answer}");
}

/// A migration, a delete and a forget change points, so each of them takes a free name.
#[tokio::test]
async fn every_call_that_changes_points_takes_the_name() {
    let forget = |id: uuid::Uuid| json!({ "action": "forget", "id": id.to_string() });
    let known = crate::retrieval::memory_payload::point_id_for(NAME, "system", "port");
    let delete = json!({ "action": "delete", "topic": "gotchas" });
    for call in [None, Some(forget(known)), Some(delete)] {
        let m = Machine::new();
        let topics = m.b.join(".codescout/memories");
        std::fs::create_dir_all(&topics).unwrap();
        std::fs::write(topics.join("gotchas.md"), "text of b").unwrap();
        m.seed("system", "port", "8080", "0000000100").await;
        // An id that names no point changes nothing.
        m.call(&m.a, forget(uuid::Uuid::nil())).await;
        match &call {
            None => drop(m.migrate(&m.b, false).await),
            // The delete can miss the file, which lies in the member's own directory.
            Some(input) => drop(Memory.call(input.clone(), &m.ctx(&m.b).await).await),
        }

        assert_eq!(m.keys(&m.b).own, NAME, "{call:?}");
        assert_ne!(m.keys(&m.a).own, NAME, "{call:?}");
    }
}

/// The anchors of a topic come from the code index, whose key stays the bare name.
#[tokio::test]
async fn a_split_project_looks_for_anchors_under_its_own_name() {
    struct Recording(Arc<std::sync::Mutex<Vec<String>>>);
    #[async_trait::async_trait]
    impl crate::retrieval::search::CodeChunkSearch for Recording {
        async fn search_code(
            &self,
            project_id: &str,
            _query: &str,
            _opts: crate::retrieval::search::SearchOpts,
        ) -> anyhow::Result<Vec<crate::retrieval::search::Hit>> {
            self.0.lock().unwrap().push(project_id.to_string());
            Ok(Vec::new())
        }
    }
    let m = Machine::new();
    m.write(&m.b, "gotchas", "text of b").await;
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let ctx = m.ctx(&m.a).await;
    ctx.agent
        .set_code_search_for_test(Arc::new(Recording(asked.clone()))
            as Arc<dyn crate::retrieval::search::CodeChunkSearch>);

    let input = json!({ "action": "write", "topic": "gotchas", "content": "text of a" });
    Memory.call(input, &ctx).await.unwrap();

    assert_ne!(m.keys(&m.a).own, NAME);
    assert_eq!(*asked.lock().unwrap(), [NAME]);
}

#[tokio::test]
async fn a_read_does_not_take_the_name() {
    let m = Machine::new();
    m.recall(&m.b).await;
    m.migrate(&m.b, true).await;
    m.write(&m.a, "gotchas", "text of a").await;

    assert_eq!(m.keys(&m.a).own, NAME);
    assert_ne!(m.keys(&m.b).own, NAME);
}

/// Each run takes the files of its own project and leaves the points of the other.
#[tokio::test]
async fn an_in_place_refresh_leaves_the_points_of_the_other_project() {
    let m = Machine::new();
    m.write(&m.a, "gotchas", "text of a").await;
    m.write(&m.b, "gotchas", "text of b").await;
    m.write(&m.b, "only-b", "more of b").await;
    let b_key = m.keys(&m.b).own;
    let before = m.under(&b_key).await;

    let dry = m.migrate(&m.a, true).await;
    assert_eq!((dry.upserted, dry.refreshed.len()), (1, 0), "{dry:?}");
    let real = m.migrate(&m.a, false).await;
    assert_eq!((real.upserted, real.refreshed.len()), (1, 0), "{real:?}");
    let records = std::fs::read_dir(m.owners().memory).unwrap();
    assert_eq!(records.count(), 2, "one record for each project, no marker");
    assert_eq!(m.under(&b_key).await, before);

    let real = m.migrate(&m.b, false).await;
    assert_eq!((real.upserted, real.refreshed.len()), (2, 0), "{real:?}");
    assert_eq!(m.under(NAME).await, [row("gotchas", "text of a")]);
}

/// Points of both projects lie under the bare name from the time before the records. The project
/// that gets a new key takes its topics from its files and a copy of the facts, once.
#[tokio::test]
async fn migrate_in_place_takes_over_what_was_stored_before_the_split() {
    let m = Machine::new();
    let topics = m.dir.path().join("home/.codescout/projects/svc/memories");
    std::fs::create_dir_all(&topics).unwrap();
    std::fs::write(topics.join("gotchas.md"), "text of b").unwrap();
    m.seed("structured", "gotchas", "text of b", "0000000100")
        .await;
    m.seed("preferences", "tone", "be brief", "0000000100")
        .await;
    m.seed("system", "port", "8080", "0000000100").await;
    m.seed("unstructured", "dated", "a fact", "2026-01-01T00:00:00Z")
        .await;
    m.write(&m.a, "gotchas", "text of a").await;
    // Later than the split, so it is a fact of `a` only.
    m.seed("unstructured", "late", "fact of a", "9999999999")
        .await;
    let shared = m.under(NAME).await;

    // The empty answer says why, and what to do.
    let (texts, answer) = m.recall(&m.b).await;
    assert_eq!(texts, Vec::<String>::new());
    let note = answer["name_conflict"].as_str().unwrap();
    assert!(
        note.contains("3 fact(s)") && note.contains("--dry-run"),
        "{note}"
    );

    let dry = m.migrate(&m.b, true).await;
    let b_key = m.keys(&m.b).own;
    assert_eq!(m.under(&b_key).await, Vec::new());
    let mut real = m.migrate(&m.b, false).await;
    for r in [&dry, &real] {
        assert_eq!((r.read, r.upserted, r.skipped), (3, 3, 0), "{r:?}");
    }
    real.copied.sort();
    assert_eq!(real.copied, ["system/port", "unstructured/dated"]);
    assert_eq!(dry.preferences_not_copied, ["tone"]);
    assert_eq!(real.preferences_not_copied, ["tone"]);
    assert_eq!(
        m.under(&b_key).await,
        [
            row("dated", "a fact"),
            row("gotchas", "text of b"),
            row("port", "8080")
        ]
    );
    assert_eq!(m.under(NAME).await, shared, "no point of `a` changed");
    let (_, answer) = m.recall(&m.b).await;
    assert!(answer.get("name_conflict").is_none(), "{answer}");

    // A forgotten fact does not come back with the next run.
    let id = crate::retrieval::memory_payload::point_id_for(&b_key, "system", "port");
    m.call(&m.b, json!({ "action": "forget", "id": id.to_string() }))
        .await;
    assert_eq!(m.migrate(&m.b, false).await.copied, Vec::<String>::new());
    assert_eq!(m.under(&b_key).await.len(), 2);
}

/// A row that fails leaves the copy open, so the next run takes it.
#[tokio::test]
async fn a_failed_copy_is_tried_again() {
    struct Broken;
    #[async_trait::async_trait]
    impl MigrationEmbedder for Broken {
        async fn embed(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
            anyhow::bail!("down")
        }
    }
    let m = Machine::new();
    m.seed("system", "port", "8080", "0000000100").await;
    m.write(&m.a, "gotchas", "text of a").await;

    let keys = m.keys(&m.b);
    let r = refresh_memories_in_place(&m.b, m.store.as_ref(), &Broken, &keys, false)
        .await
        .unwrap();
    assert_eq!((r.skipped, r.copied.len()), (1, 0), "{r:?}");

    assert_eq!(m.migrate(&m.b, false).await.copied, ["system/port"]);
}

/// `codescout index --verify` counts the points of its own project only.
#[cfg(all(feature = "remote-embed", not(feature = "server-stack")))]
#[tokio::test]
async fn verify_reports_no_topic_of_the_other_project() {
    let m = Machine::new();
    m.write(&m.a, "gotchas", "text of a").await;
    m.write(&m.b, "gotchas", "text of b").await;
    m.write(&m.b, "only-b", "more of b").await;

    for (root, topics) in [(&m.a, 1), (&m.b, 2)] {
        let ctx = m.ctx(root).await;
        let r = crate::tools::semantic::IndexVerify
            .call(json!({}), &ctx)
            .await
            .unwrap();
        let memories = &r["memories"];
        assert_eq!(memories["on_disk"], topics, "{r}");
        assert_eq!(memories["in_store"], topics, "{r}");
        for count in ["missing_count", "orphan_count", "stale_count"] {
            assert_eq!(memories[count], 0, "{count}: {r}");
        }
    }
    // Until `b` has copied the older facts, its report names the command.
    m.seed("system", "port", "8080", "0000000100").await;
    let verify_b = || async {
        let ctx = m.ctx(&m.b).await;
        let tool = crate::tools::semantic::IndexVerify;
        let r = tool.call(json!({}), &ctx).await.unwrap();
        r["memories"]["hint"].as_str().unwrap().to_string()
    };
    assert!(verify_b().await.contains("migrate-memories --in-place"));
    m.migrate(&m.b, false).await;
    let hint = verify_b().await;
    assert!(!hint.contains("migrate-memories"), "{hint}");
}
