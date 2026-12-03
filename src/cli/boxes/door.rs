//! The command line's door to `doc` for the box functions of [`crate::memory::intent::boxes`]: the
//! librarian `doc` tool on the context of [`crate::cli::open_ctx`], so `codescout box <key>` and
//! `memory(box=…)` run one implementation.
//!
//! The door calls the tool and nothing else. It writes no `usage.db` row: the `call:box` row of the
//! verb is the record of the run, as the server's row of the `memory` call is on the other route.
//! It takes no write lock: a write verb takes the project write lock once
//! ([`crate::cli::write_lock::take`]) and holds it across every `find`, `get` and `update` the verb
//! makes, as the server holds the lock of the `memory` call. A second take in the same process
//! waits for the first and is refused at the timeout (`write_lock::take_at` opens its own file
//! description), so the door does not go through `cli::call::run_recorded`, whose `run_tool` takes
//! the lock for each write call.
//!
//! The door also implements [`DocDoor::set_anchors`], the one seam that writes a decision's
//! reserved `anchors` key: it calls the in-crate writer of
//! [`crate::librarian::tools::lifecycle_anchors`] under the checkout write lock of an opted-in
//! checkout, the lock every `doc` write takes (E6b-R27).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use serde_json::Value;

use crate::librarian::adapter::bridge_recoverable_error;
use crate::librarian::lifecycle::anchor::Anchor;
use crate::librarian::tools::lifecycle_anchors::write_anchors;
use crate::librarian::tools::{all_tools, Tool, ToolContext};
use crate::memory::intent::boxes::DocDoor;

/// The librarian `doc` tool on a command-line context, as a [`DocDoor`].
pub struct LibrarianDoor<'a> {
    doc: Arc<dyn Tool>,
    ctx: &'a ToolContext,
    root: PathBuf,
}

impl<'a> LibrarianDoor<'a> {
    /// The door over the librarian `doc` tool on `ctx`. Its root is the project `ctx` resolved
    /// (`current_project.abs_path`, canonical), the root `doc(create)` files a box entry under, so
    /// the readme the door reads and the folder `doc` writes in are one folder.
    pub fn new(ctx: &'a ToolContext) -> Result<Self> {
        let root = ctx
            .current_project
            .as_ref()
            .map(|p| p.abs_path.clone())
            .ok_or_else(|| {
                anyhow!(
                    "no project to open a box in; run it inside a project or pass `--project <dir>`"
                )
            })?;
        let doc = all_tools()
            .into_iter()
            .find(|t| t.name() == "doc")
            .ok_or_else(|| anyhow!("the librarian `doc` tool is not registered"))?;
        Ok(Self { doc, ctx, root })
    }
}

#[async_trait::async_trait]
impl DocDoor for LibrarianDoor<'_> {
    /// The tool's own `call`, with its refusal bridged to the host `RecoverableError`, as the
    /// memory route's adapter bridges it, so a refusal reads the same on both routes.
    async fn call(&self, input: Value) -> Result<Value> {
        self.doc
            .call(self.ctx, input)
            .await
            .map_err(bridge_recoverable_error)
    }

    fn root(&self) -> &Path {
        &self.root
    }
    /// The in-crate writer of the anchors ([`write_anchors`]) on this door's context. Its refusal
    /// is bridged to the host `RecoverableError` with its kind, as [`DocDoor::call`] bridges
    /// `doc`'s. `id` is the key of a document the checkout's derived index holds; a 16-hex id is
    /// refused (`RefusalKind::HexId`), and so is a checkout that has not opted in. On an opted-in
    /// checkout the write holds the checkout write lock of the session's git root, as every `doc`
    /// write does (E6b-R27).
    async fn set_anchors(&self, id: &str, anchors: &[Anchor]) -> Result<Value> {
        let _checkout = match crate::librarian::tools::derived_checkout(self.ctx) {
            Ok(Some(project)) => Some(
                crate::agent::acquire_checkout_lock(
                    &project.git_root,
                    std::time::Duration::from_secs(self.ctx.write_lock_timeout_secs),
                    "box.set_anchors",
                )
                .await?,
            ),
            _ => None,
        };
        write_anchors(self.ctx, id, anchors)
            .await
            .map_err(bridge_recoverable_error)
    }
}

/// Fixtures of the box verbs' tests in a linked worktree (E6a-R7): an opted-in checkout with the box
/// `k`, a linked worktree of it, and a librarian context whose session is in the worktree and
/// reads its derived index, as `open_ctx` builds one there.
#[cfg(test)]
pub(super) mod worktree_testkit {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use crate::librarian::tools::testfixture::derived_ctx;
    use crate::librarian::tools::ToolContext;

    /// The readme of the box `k`.
    pub(in crate::cli::boxes) const README: &str = "docs/boxes/k/k/readme.md";
    /// The entry "Lock wait" of the box `k`, a finding.
    pub(in crate::cli::boxes) const LOCK_WAIT: &str = "docs/boxes/k/k/2026-11-01-lock-wait.md";

    /// The text of [`LOCK_WAIT`].
    pub(in crate::cli::boxes) const LOCK_WAIT_TEXT: &str =
        "---\nentry_kind: finding\ntitle: Lock wait\nstatus: open\nstatus_since: 2026-11-01\n\
         created: 2026-11-01\n---\nmain body\n";

    /// A decision of the box `k`, anchored to `src/a.rs`.
    pub(in crate::cli::boxes) fn decision(title: &str) -> String {
        let hash = crate::librarian::lifecycle::anchor::hash_text("pub fn a() {}\n");
        format!(
            "---\nentry_kind: decision\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-01\n\
             created: 2026-11-01\nanchors:\n- \"src/a.rs sha256:{hash}\"\n---\nWe chose it.\n"
        )
    }

    /// The readme of the box `key` (`kinds` entry kinds), with `commit: <commit>` when given.
    pub(in crate::cli::boxes) fn readme(key: &str, kinds: &str, commit: Option<&str>) -> String {
        format!(
            "---\nkind: collection\ntitle: {key}\nlifetime: ledger\nentry_kinds: [{kinds}]\n\
             statuses: {{open: open, done: terminal, superseded: terminal, promoted: terminal}}\n\
             initial_status: open\n{}---\nThe readme body.\n",
            commit.map(|c| format!("commit: {c}\n")).unwrap_or_default()
        )
    }

    pub(in crate::cli::boxes) struct Session {
        pub(in crate::cli::boxes) _tmp: tempfile::TempDir,
        pub(in crate::cli::boxes) main: PathBuf,
        pub(in crate::cli::boxes) wt: PathBuf,
        pub(in crate::cli::boxes) ctx: ToolContext,
    }

    /// An opted-in checkout that commits the box `k` (kinds `finding` and `decision`, `commit:
    /// <commit>` when given), the anchor target `src/a.rs` and `files`, its linked worktree `feat`
    /// (which holds the same files) and the worktree session's context.
    pub(in crate::cli::boxes) fn session(commit: Option<&str>, files: &[(&str, &str)]) -> Session {
        session_with_readme(&readme("k", "finding, decision", commit), files)
    }

    /// [`session`] over the readme text `readme` of the box `k`, for a test that needs a readme key
    /// [`readme`] does not write (for example `entry_cap`).
    pub(in crate::cli::boxes) fn session_with_readme(
        readme: &str,
        files: &[(&str, &str)],
    ) -> Session {
        let mut all = vec![(README, readme), ("src/a.rs", "pub fn a() {}\n")];
        all.extend_from_slice(files);
        let (tmp, main, wt, project) = crate::librarian::derived::testkit::linked_worktree(&all);
        Session {
            _tmp: tmp,
            main,
            wt,
            ctx: derived_ctx(project, &[]),
        }
    }

    /// Every file under `root` but the git folder, `.codescout` and `.worktrees`, by relative path:
    /// what a checkout holds, to compare before and after a write.
    pub(in crate::cli::boxes) fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if [".git", ".codescout", ".worktrees"].contains(&rel.as_str()) {
                    continue;
                }
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    out.insert(rel, std::fs::read(&path).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(root, root, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;
    use tempfile::TempDir;

    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project;
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::{Root, WorkspaceConfig};
    use crate::memory::intent::boxes::{box_add, box_list, box_now};
    use crate::tools::RecoverableError;

    /// An opted-in git checkout in a tempdir with the box `probe` committed by hand, so the catalog
    /// has no row for its readme, and a librarian context whose current project is the checkout, as
    /// `open_ctx` resolves it.
    fn checkout_with_a_box() -> (TempDir, PathBuf, ToolContext) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[(
            "docs/boxes/probe/probe/readme.md",
            "---\nkind: collection\ntitle: Probe\nlifetime: ledger\nentry_kinds: [finding, question]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\nA box.\n",
        )]);
        let project = current_project::resolve(&root, &WorkspaceConfig::default()).unwrap();
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(project))
            .build();
        (tmp, root, ctx)
    }

    #[tokio::test]
    async fn a_box_the_catalog_has_no_row_for_takes_an_entry_through_the_librarian_door() {
        let (_tmp, root, ctx) = checkout_with_a_box();
        let door = LibrarianDoor::new(&ctx).unwrap();
        assert_eq!(door.root(), root.as_path());

        let added = box_add(&door, "probe", "finding", "First probe", "Body.\n", None)
            .await
            .unwrap_or_else(|e| panic!("add through the librarian door: {e:#}"));
        let path = added["entry"]["path"].as_str().unwrap().to_string();
        assert!(
            path.starts_with("docs/boxes/probe/probe/"),
            "the entry is filed in the box folder of the door's root: {added}"
        );

        let listed = box_list(&door, "probe").await.unwrap();
        assert_eq!(listed["count"], json!(1), "{listed}");
        assert_eq!(listed["entries"][0]["title"], json!("First probe"));

        box_now(&door, "probe", "First probe", "measuring")
            .await
            .unwrap_or_else(|e| panic!("now through the librarian door: {e:#}"));
        let text = std::fs::read_to_string(root.join(&path)).unwrap();
        assert!(text.contains("## Now\n\nmeasuring"), "{text}");
    }

    #[tokio::test]
    async fn the_door_updates_the_frontmatter_of_a_readme_by_the_key_of_its_box() {
        let (_tmp, root, ctx) = checkout_with_a_box();
        let door = LibrarianDoor::new(&ctx).unwrap();
        door.call(json!({
            "action": "create",
            "kind": "collection",
            "rel_path": "docs/boxes/made/made/readme.md",
            "title": "Made",
            "extra": {
                "lifetime": "ledger",
                "entry_kinds": ["finding"],
                "statuses": {"open": "open", "done": "terminal"},
                "initial_status": "open",
            },
            "body": "A box.\n",
        }))
        .await
        .unwrap_or_else(|e| panic!("the make: {e:#}"));

        door.call(json!({
            "action": "update",
            "id": "[[made-made]]",
            "patch": {"extra": {
                "entry_kinds": ["finding", "memory"],
                "statuses": {"open": "open", "done": "terminal", "kept": "deferred"},
            }},
        }))
        .await
        .unwrap_or_else(|e| panic!("a readme update through the door: {e:#}"));

        let text = std::fs::read_to_string(root.join("docs/boxes/made/made/readme.md")).unwrap();
        assert!(text.contains("memory"), "{text}");
        assert!(text.contains("kept"), "{text}");
        assert!(text.contains("A box."), "the body is kept: {text}");
    }

    #[tokio::test]
    async fn the_door_replaces_a_nested_extra_value_whole_and_keeps_the_order_sent() {
        let (_tmp, root, ctx) = checkout_with_a_box();
        let door = LibrarianDoor::new(&ctx).unwrap();
        door.call(json!({
            "action": "create",
            "kind": "collection",
            "rel_path": "docs/boxes/made/made/readme.md",
            "title": "Made",
            "extra": {
                "lifetime": "ledger",
                "entry_kinds": ["finding"],
                "statuses": {"open": "open", "zeta": "blocked", "done": "terminal"},
                "initial_status": "open",
            },
            "body": "A box.\n",
        }))
        .await
        .unwrap();
        door.call(json!({
            "action": "update",
            "id": "[[made-made]]",
            "patch": {"extra": {"statuses": {"open": "open", "zeta": "blocked", "done": "terminal", "kept": "deferred"}}},
        }))
        .await
        .unwrap();
        let text = std::fs::read_to_string(root.join("docs/boxes/made/made/readme.md")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let at = lines.iter().position(|l| *l == "statuses:").expect(&text);
        assert_eq!(
            lines[at + 1..at + 5],
            [
                "  open: open",
                "  zeta: blocked",
                "  done: terminal",
                "  kept: deferred"
            ],
            "the map is replaced whole, in the order sent: {text}"
        );
    }

    #[tokio::test]
    async fn a_refusal_of_doc_through_the_librarian_door_names_what_the_box_declares() {
        let (_tmp, _root, ctx) = checkout_with_a_box();
        let door = LibrarianDoor::new(&ctx).unwrap();

        let err = box_add(&door, "probe", "bogus", "Title", "body\n", None)
            .await
            .unwrap_err();

        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal the agent can correct, not a failure: {err:#}"));
        assert!(
            refusal
                .message
                .contains("(box `probe` declares entry_kinds: finding, question)"),
            "{refusal:?}"
        );
    }
    /// An opted-in checkout (a committed root `.gitignore` that holds `/.codescout/derived.db*`)
    /// with the box `log` (a decision and a finding kind) written by hand, and a librarian context
    /// that reads its derived index, as `open_ctx` builds one for this repository.
    fn opted_in_checkout_with_a_box() -> (TempDir, PathBuf, ToolContext) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[(
            "docs/boxes/log/log/readme.md",
            "---\nkind: collection\ntitle: Log\nlifetime: ledger\nentry_kinds: [decision, finding]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\nA box.\n",
        )]);
        let project = current_project::resolve(&root, &WorkspaceConfig::default()).unwrap();
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(project))
            .build();
        assert!(
            crate::librarian::tools::derived_checkout(&ctx)
                .unwrap()
                .is_some(),
            "precondition: the context reads the checkout's derived index"
        );
        (tmp, root, ctx)
    }

    /// On an opted-in checkout `doc(create)` names a new entry by `key` and `rel_path` and leaves
    /// out `id` and `abs_path` (E4c-2). The box writes of the command line still reach it: `add`
    /// files it and names it by its key, `now` and `close` rewrite it, `list` lists it, and the
    /// anchors of a decision are written by its key.
    // mutation: `created_path` reads only `abs_path`.
    #[tokio::test]
    async fn box_writes_through_the_librarian_door_work_on_an_opted_in_checkout() {
        use crate::memory::intent::boxes::{box_close, created_path, file_entry, NewBoxEntry};
        let (_tmp, root, ctx) = opted_in_checkout_with_a_box();
        let door = LibrarianDoor::new(&ctx).unwrap();

        let added = box_add(&door, "log", "finding", "Saw Y", "## Now\n\nold\n", None)
            .await
            .unwrap_or_else(|e| panic!("add on an opted-in checkout: {e:#}"));
        let key = added["entry"]["key"].as_str().unwrap().to_string();
        assert_eq!(
            added["entry"]["id"],
            json!(key),
            "named by its key: {added}"
        );
        let path = root.join(added["entry"]["path"].as_str().unwrap());
        assert!(path.is_file(), "{added}");

        box_now(&door, "log", "Saw Y", "measuring")
            .await
            .unwrap_or_else(|e| panic!("now on an opted-in checkout: {e:#}"));
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("## Now\n\nmeasuring"));
        let listed = box_list(&door, "log").await.unwrap();
        assert_eq!(listed["count"], json!(1), "{listed}");
        box_close(&door, "log", "Saw Y", "done", "seen")
            .await
            .unwrap_or_else(|e| panic!("close on an opted-in checkout: {e:#}"));
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("status: done"));

        let created = file_entry(
            &door,
            "log",
            &NewBoxEntry {
                kind: Some("decision"),
                title: "Pick X",
                body: "Body.\n",
                status: None,
                fields: None,
                tags: &[],
            },
        )
        .await
        .unwrap();
        assert!(
            created.get("abs_path").is_none() && created.get("id").is_none(),
            "precondition: the derived answer names no abs_path and no id: {created}"
        );
        let file = created_path(door.root(), &created);
        assert!(Path::new(&file).is_file(), "{file}: {created}");
        let anchor = Anchor::parse(&format!("src/a.rs#f sha256:{}", "c".repeat(64))).unwrap();
        let done = door
            .set_anchors(created["key"].as_str().unwrap(), &[anchor])
            .await
            .unwrap_or_else(|e| panic!("anchors by the key of a derived answer: {e:#}"));
        assert_eq!(done["anchors"], json!(1), "{done}");
    }
    /// An opted-in checkout with the decision box `log` and the committed file `src/a.rs` (an
    /// anchor target), and a librarian context that reads its derived index.
    fn anchor_checkout() -> (TempDir, PathBuf, ToolContext) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[
            (
                "docs/boxes/log/log/readme.md",
                "---\nkind: collection\ntitle: Log\nlifetime: ledger\nentry_kinds: [decision, finding]\n\
                 statuses: {open: open, done: terminal}\ninitial_status: open\n---\nA box.\n",
            ),
            ("src/a.rs", "fn f() {}\n"),
        ]);
        let project = current_project::resolve(&root, &WorkspaceConfig::default()).unwrap();
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(project))
            .build();
        assert!(
            crate::librarian::tools::derived_checkout(&ctx)
                .unwrap()
                .is_some(),
            "precondition: the checkout has opted in"
        );
        (tmp, root, ctx)
    }

    /// The 16-hex id the old catalog keys the file of a `doc(create)` answer by: `sha256` of the
    /// file's absolute path.
    fn hex_id_of(root: &Path, created: &serde_json::Value) -> String {
        let file = crate::memory::intent::boxes::created_path(root, created);
        crate::librarian::ids::artifact_id_from_abs(Path::new(&file))
    }

    fn row_count(ctx: &ToolContext) -> i64 {
        ctx.catalog
            .lock()
            .conn
            .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
            .unwrap()
    }

    /// E6a-R4 through the real door: on an opted-in checkout the box verbs that write anchors
    /// address the entry by the key `create` names, the file takes the anchors, and the anchor
    /// write inserts no catalog row. `add --anchor` files the decision (its handle is the key
    /// because the derived answer has no `id`); `reaffirm` re-writes the list by the key `find`
    /// lists.
    // mutation: `created_anchor_handle` returns the hex id of the file, not the key.
    #[tokio::test]
    async fn the_door_writes_anchors_by_key_on_an_opted_in_checkout() {
        use crate::memory::intent::boxes::{created_anchor_handle, file_entry, NewBoxEntry};
        use crate::memory::intent::decisions::{box_reaffirm, file_decision};
        let (_tmp, root, ctx) = anchor_checkout();
        let door = LibrarianDoor::new(&ctx).unwrap();

        // The handle `add --anchor` and `supersede` write by: the key, since the answer has no id.
        let created = file_entry(
            &door,
            "log",
            &NewBoxEntry {
                kind: Some("decision"),
                title: "Pick X",
                body: "Body.\n",
                status: None,
                fields: None,
                tags: &[],
            },
        )
        .await
        .unwrap();
        assert!(created.get("id").is_none(), "precondition: {created}");
        let key = created["key"].as_str().unwrap().to_string();
        assert_eq!(created_anchor_handle(&created), key);
        let rows = row_count(&ctx);
        let anchor = Anchor::parse(&format!("src/a.rs#f sha256:{}", "c".repeat(64))).unwrap();
        let done = door
            .set_anchors(&created_anchor_handle(&created), &[anchor])
            .await
            .unwrap_or_else(|e| panic!("anchors by the key of a derived answer: {e:#}"));
        assert_eq!(
            done,
            json!({"key": key, "rel_path": created["rel_path"], "anchors": 1}),
            "the answer names the entry by key and rel_path"
        );
        assert_eq!(row_count(&ctx), rows, "the anchor write inserted no row");

        // The verbs: file a second decision with an anchor, then reaffirm it with another one.
        let filed = file_decision(
            &door,
            "log",
            &NewBoxEntry {
                kind: Some("decision"),
                title: "Pick Y",
                body: "Body.\n",
                status: None,
                fields: None,
                tags: &[],
            },
            &["src/a.rs".to_string()],
            // `Pick X` anchors `src/a.rs#f`, which overlaps this whole-file anchor: declared different.
            std::slice::from_ref(&key),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("add --anchor on an opted-in checkout: {e:#}"));
        assert_eq!(filed["anchors"], json!(1), "{filed}");
        let file = root.join(filed["rel_path"].as_str().unwrap());
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("src/a.rs"), "{text}");

        let rows = row_count(&ctx);
        box_reaffirm(
            &door,
            "log",
            "Pick Y",
            Some(&["src/a.rs".to_string()]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("reaffirm on an opted-in checkout: {e:#}"));
        assert_eq!(
            row_count(&ctx),
            rows,
            "reaffirm's anchor write inserted no row"
        );
    }

    /// T14-C1 (E6b Task 12): on a checkout whose old-catalog rows are not kept (solo opted in,
    /// writes on) `create` rows no entry, and the box writes reach it by key: the anchors,
    /// `reaffirm` (its anchors, then its `doc(get)` rewrite) and `set` all resolve over the derived
    /// index, and the old catalog stays empty. The hex id of the file is refused through the door,
    /// classed `HexId` after the bridge, so a box verb matches it by kind (H1).
    // mutation: drop `with_kind` from `bridge_recoverable_error`.
    #[tokio::test]
    async fn a_stopped_checkout_writes_box_entries_that_have_no_row() {
        use crate::memory::intent::boxes::{box_set, file_entry, NewBoxEntry};
        use crate::memory::intent::decisions::box_reaffirm;
        let (_tmp, root, ctx) = anchor_checkout();
        assert!(
            !crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
            "precondition: the checkout's rows are not kept"
        );
        let door = LibrarianDoor::new(&ctx).unwrap();
        let created = file_entry(
            &door,
            "log",
            &NewBoxEntry {
                kind: Some("decision"),
                title: "Pick X",
                body: "Body.\n",
                status: None,
                fields: None,
                tags: &[],
            },
        )
        .await
        .unwrap();
        assert_eq!(row_count(&ctx), 0, "precondition: the entry has no row");
        let anchor = Anchor::parse(&format!("src/a.rs#f sha256:{}", "c".repeat(64))).unwrap();

        let key = created["key"].as_str().unwrap().to_string();
        door.set_anchors(&key, std::slice::from_ref(&anchor))
            .await
            .unwrap_or_else(|e| panic!("anchors by key: {e:#}"));
        let err = door
            .set_anchors(&hex_id_of(door.root(), &created), &[anchor])
            .await
            .expect_err("a hex id is refused");
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal the agent can correct: {err:#}"));
        assert_eq!(
            refusal.kind,
            Some(crate::tools::RefusalKind::HexId),
            "{refusal:?}"
        );
        assert!(refusal.message.contains("by its key"), "{refusal:?}");
        assert!(!refusal.message.contains('\n'), "{refusal:?}");
        box_reaffirm(
            &door,
            "log",
            "Pick X",
            Some(&["src/a.rs".to_string()]),
            Some("still right"),
        )
        .await
        .unwrap_or_else(|e| panic!("reaffirm: {e:#}"));
        box_set(
            &door,
            "log",
            "Pick X",
            Some("Pick X again"),
            &serde_json::Map::new(),
            None,
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("set: {e:#}"));

        let file = root.join(created["rel_path"].as_str().unwrap());
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("still right") && text.contains("Pick X again"),
            "{text}"
        );
        assert_eq!(row_count(&ctx), 0, "no write made a row");
    }

    /// A door that records the `id` of every `doc` call and anchor write it passes on.
    struct Recording<'a> {
        inner: LibrarianDoor<'a>,
        ids: std::sync::Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl DocDoor for Recording<'_> {
        async fn call(&self, input: Value) -> Result<Value> {
            if let Some(id) = input.get("id").and_then(Value::as_str) {
                self.ids.lock().unwrap().push(id.to_owned());
            }
            self.inner.call(input).await
        }
        fn root(&self) -> &Path {
            self.inner.root()
        }
        async fn set_anchors(&self, id: &str, anchors: &[Anchor]) -> Result<Value> {
            self.ids.lock().unwrap().push(id.to_owned());
            self.inner.set_anchors(id, anchors).await
        }
    }

    /// K1: in a main checkout (no linked worktree) with no catalog file (the context's catalog is in
    /// memory and holds no row for the entries), every box write that names an entry hands `doc`
    /// its key, never a 16-hex id, and lands: `edit`, `now`, `set` and `close` on a finding,
    /// `reaffirm` and `supersede` on a decision. The old catalog stays empty.
    // mutation: `entry_handle` returns the hex id of the file (the recorded ids name it).
    #[tokio::test]
    async fn box_edit_on_an_entry_with_no_catalog_row_works_in_a_main_checkout() {
        use crate::memory::intent::boxes::{
            box_close, box_edit, box_set, linked_worktree, NewBoxEntry,
        };
        use crate::memory::intent::decisions::{box_reaffirm, box_supersede, file_decision};
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[
            (
                "docs/boxes/log/log/readme.md",
                "---\nkind: collection\ntitle: Log\nlifetime: ledger\nentry_kinds: [decision, finding]\n\
                 statuses: {open: open, done: terminal, superseded: terminal}\n\
                 initial_status: open\n---\nA box.\n",
            ),
            ("src/a.rs", "fn f() {}\n"),
        ]);
        let project = current_project::resolve(&root, &WorkspaceConfig::default()).unwrap();
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(project))
            .build();
        assert!(
            linked_worktree(&root).is_none(),
            "precondition: a main checkout"
        );
        assert!(
            !root.join(".codescout/catalog.db").exists(),
            "precondition: no catalog file"
        );
        let door = Recording {
            inner: LibrarianDoor::new(&ctx).unwrap(),
            ids: std::sync::Mutex::new(Vec::new()),
        };

        let added = box_add(&door, "log", "finding", "Saw Y", "## Now\n\nold\n", None)
            .await
            .unwrap_or_else(|e| panic!("add: {e:#}"));
        assert_eq!(row_count(&ctx), 0, "precondition: the entry has no row");
        let finding = root.join(added["entry"]["path"].as_str().unwrap());
        box_edit(&door, "log", "Saw Y", "old", "edited")
            .await
            .unwrap_or_else(|e| panic!("edit: {e:#}"));
        let edited = std::fs::read_to_string(&finding).unwrap();
        assert!(
            edited.contains("## Now\n\nedited") && !edited.contains("\nold\n"),
            "{edited}"
        );
        box_now(&door, "log", "Saw Y", "measuring")
            .await
            .unwrap_or_else(|e| panic!("now: {e:#}"));
        box_set(
            &door,
            "log",
            "Saw Y",
            Some("Saw Y again"),
            &serde_json::Map::new(),
            None,
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("set: {e:#}"));
        box_close(&door, "log", "Saw Y again", "done", "seen")
            .await
            .unwrap_or_else(|e| panic!("close: {e:#}"));
        let text = std::fs::read_to_string(&finding).unwrap();
        assert!(
            text.contains("title: Saw Y again") && text.contains("status: done"),
            "{text}"
        );
        assert!(text.contains("measuring"), "{text}");

        let decision = |title| NewBoxEntry {
            kind: Some("decision"),
            title,
            body: "We chose it.\n",
            status: None,
            fields: None,
            tags: &[],
        };
        let filed = file_decision(
            &door,
            "log",
            &decision("Pick X"),
            &["src/a.rs".to_string()],
            &[],
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("add --anchor: {e:#}"));
        let old_key = filed["key"].as_str().unwrap().to_string();
        box_reaffirm(&door, "log", "Pick X", None, Some("still right"))
            .await
            .unwrap_or_else(|e| panic!("reaffirm: {e:#}"));
        box_supersede(&door, "log", &[old_key.as_str()], &decision("Pick Z"), &[])
            .await
            .unwrap_or_else(|e| panic!("supersede: {e:#}"));
        let old = std::fs::read_to_string(root.join(filed["rel_path"].as_str().unwrap())).unwrap();
        assert!(
            old.contains("still right") && old.contains("status: superseded"),
            "{old}"
        );
        assert_eq!(row_count(&ctx), 0, "no write made a row");
        let ids = door.ids.lock().unwrap().clone();
        assert!(!ids.is_empty(), "the verbs called `doc` by id");
        for id in &ids {
            assert!(
                !crate::librarian::identity::repo_name::is_hex16(id),
                "an entry is named by its key, not a hex id: {ids:?}"
            );
        }
    }

    /// The anchor seam on the command-line door: a decision of a box takes the list, and an entry of
    /// another kind is refused with the host `RecoverableError` the memory route's refusals use.
    #[tokio::test]
    async fn the_librarian_door_writes_anchors_on_a_decision_and_bridges_its_refusal() {
        let (_tmp, root, ctx) = checkout_with_a_box();
        let dir = root.join("docs/boxes/log/log");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("readme.md"),
            "---\nkind: collection\ntitle: Log\nlifetime: ledger\nentry_kinds: [decision, finding]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\nA box.\n",
        )
        .unwrap();
        let door = LibrarianDoor::new(&ctx).unwrap();
        let decision = box_add(&door, "log", "decision", "Pick X", "Body.\n", None)
            .await
            .unwrap_or_else(|e| panic!("add a decision: {e:#}"));
        let finding = box_add(&door, "log", "finding", "Saw Y", "Body.\n", None)
            .await
            .unwrap_or_else(|e| panic!("add a finding: {e:#}"));
        let anchor = Anchor::parse(&format!("src/a.rs#f sha256:{}", "c".repeat(64))).unwrap();

        let id = decision["entry"]["id"].as_str().unwrap();
        let done = door
            .set_anchors(id, std::slice::from_ref(&anchor))
            .await
            .unwrap();
        assert_eq!(done["anchors"], json!(1), "{done}");
        let path = decision["entry"]["path"].as_str().unwrap();
        let text = std::fs::read_to_string(root.join(path)).unwrap();
        assert!(
            text.contains(&format!("- {}", anchor.render()))
                || text.contains(&format!("- '{}'", anchor.render())),
            "{text}"
        );

        let id = finding["entry"]["id"].as_str().unwrap();
        let err = door.set_anchors(id, &[anchor]).await.unwrap_err();
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal the agent can correct, not a failure: {err:#}"));
        assert!(refusal.message.contains("decision"), "{refusal:?}");
    }

    #[test]
    fn the_librarian_door_needs_a_resolved_project() {
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
        let err = LibrarianDoor::new(&ctx).err().expect("no project, no door");
        assert!(format!("{err:#}").contains("--project <dir>"), "{err:#}");
    }
}
