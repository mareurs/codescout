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

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use serde_json::Value;

use crate::librarian::adapter::bridge_recoverable_error;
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

    /// A git checkout in a tempdir with the box `probe` written to disk by hand, so the catalog has
    /// no row for its readme, and a librarian context whose current project is the checkout, as
    /// `open_ctx` resolves it.
    fn checkout_with_a_box() -> (TempDir, PathBuf, ToolContext) {
        let tmp = TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        git2::Repository::init(&root).unwrap();
        let dir = root.join("docs/trackers/ledgers/probe");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("readme.md"),
            "---\nkind: collection\ntitle: Probe\nentry_kinds: [finding, question]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\nA box.\n",
        )
        .unwrap();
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
            path.starts_with(&format!("{}/docs/trackers/ledgers/probe/", root.display())),
            "the entry is filed in the box folder of the door's root: {added}"
        );

        let listed = box_list(&door, "probe").await.unwrap();
        assert_eq!(listed["count"], json!(1), "{listed}");
        assert_eq!(listed["entries"][0]["title"], json!("First probe"));

        box_now(&door, "probe", "First probe", "measuring")
            .await
            .unwrap_or_else(|e| panic!("now through the librarian door: {e:#}"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("## Now\n\nmeasuring"), "{text}");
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

    #[test]
    fn the_librarian_door_needs_a_resolved_project() {
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
        let err = LibrarianDoor::new(&ctx).err().expect("no project, no door");
        assert!(format!("{err:#}").contains("--project <dir>"), "{err:#}");
    }
}
