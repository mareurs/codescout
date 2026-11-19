//! The subject of a derived read that takes a document key (E4b-2 Task 3).
//!
//! The actions listed in `DERIVED_READ_ACTIONS` take a document `id` that is a 16-hex id or a key, and
//! `resolve_doc_refs` leaves it as given when the call reads the checkout's derived index
//! (E4a-R14). [`with_subject`] is where those actions resolve it: one door that
//! opens the index once, resolves the id over it ([`resolve_for_read`], E4b2-R3), and runs the
//! tool's read over the open index with the subject and the old ids.

use anyhow::Result;
use rusqlite::Connection;

use super::doc_ref::{old_ids, resolve_for_read, OldIds, ReadResolution, ReadTarget};
use super::get_derived::{read_fresh, refuse_unless_recoverable};
use super::{derived_checkout, ToolContext};
use crate::librarian::derived::build::NAME_COMMITTED;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::Fresh;
use crate::librarian::identity::grammar::{parse_target, Reference};

/// What [`with_subject`] gives back.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Read<T> {
    /// The read ran over the derived index: its value, and the document it read.
    Derived { value: T, target: ReadTarget },
    /// The old catalog's row with this id serves the call: the context does not read the derived
    /// index (the id is as given), or the index sends a hex id to the old catalog
    /// ([`ReadResolution::OldCatalog`], E4a-R18).
    OldCatalog(String),
}

/// `read` over the derived index, for the document `id` names.
///
/// With no derived checkout ([`derived_checkout`] is `None`), [`Read::OldCatalog`] with `id` as
/// given, and `read` does not run. Otherwise the index is opened and refreshed once
/// ([`read_fresh`], on a blocking thread and with no catalog lock held, E4a-R20), `id` is resolved
/// over it ([`resolve_for_read`]; its refusals never name `reindex`) and the old ids are read
/// ([`old_ids`]), both on this side of the second hop because they take `&ToolContext`, which is
/// not `'static`. `read` then runs on a second blocking thread, which owns the open index.
///
/// A refusal of either hop is passed on; any other error of `read` becomes a recoverable refusal
/// that carries its outermost message only, and its full chain is logged at `warn`. A panic of
/// the thread stays a plain error.
pub(super) async fn with_subject<T: Send + 'static>(
    ctx: &ToolContext,
    id: &str,
    read: impl FnOnce(&Fresh, &ReadTarget, &OldIds) -> Result<T> + Send + 'static,
) -> Result<Read<T>> {
    let Some(project) = derived_checkout(ctx)? else {
        return Ok(Read::OldCatalog(id.to_string()));
    };
    let fresh = read_fresh(project, Ok).await?;
    let target = match resolve_for_read(ctx, project, &fresh, "id", id)? {
        ReadResolution::OldCatalog { id } => return Ok(Read::OldCatalog(id)),
        ReadResolution::Checkout(target) => target,
    };
    let ids = old_ids(ctx, project)?;
    tokio::task::spawn_blocking(move || {
        let value = read(&fresh, &target, &ids)?;
        Ok(Read::Derived { value, target })
    })
    .await
    .map_err(|e| anyhow::anyhow!("reading the derived index of this checkout failed: {e}"))?
    .map_err(refuse_unless_recoverable)
}

/// What a `mutates` form of an event section shows as the artifact it changed (`event_list`'s
/// `mutates_artifacts`, `graph`'s `mutates` edge): the old id of the document that `[[key]]` (or
/// `[[repo/key]]` of this checkout's committed name) names when the index holds exactly one with
/// that key, else the form's own text (a document the index lacks or shares the key of, another
/// repository, an entry `[[key:TOKEN]]`).
pub(super) fn old_id_of_form(conn: &Connection, ids: &OldIds, form: &str) -> Result<String> {
    let inner = form
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
        .unwrap_or(form);
    let Reference::File { repo, key } = parse_target(inner) else {
        return Ok(form.to_owned());
    };
    if let Some(qualifier) = repo {
        let (name, source) = query::checkout_name(conn)?;
        if source != NAME_COMMITTED || name != qualifier.as_str() {
            return Ok(form.to_owned());
        }
    }
    match query::documents_with_key(conn, key.as_str())?.as_slice() {
        [rel_path] => Ok(ids.id_for(rel_path)),
        _ => Ok(form.to_owned()),
    }
}

/// The names a derived read shows for one document beside its old id: its `key` (`None` when the
/// file name gives none) and its `rel_path`, relative to the document's own git root with forward
/// slashes (E4c1-R4). `get`, `find` and `workspace_state_at` put them in their items through
/// [`DocNames::put`], so the two fields have one shape in every derived read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocNames {
    pub key: Option<String>,
    pub rel_path: String,
}

impl DocNames {
    pub(crate) fn new(rel_path: String, key: Option<String>) -> DocNames {
        DocNames { key, rel_path }
    }

    pub(crate) fn from_row(row: &query::DocumentRow) -> DocNames {
        DocNames::new(row.rel_path.clone(), row.key.clone())
    }

    /// Insert `"key"` (the key, or `null`) and `"rel_path"` into `obj`.
    pub(crate) fn put(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("key".into(), serde_json::json!(self.key));
        obj.insert("rel_path".into(), serde_json::json!(self.rel_path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::derived::testkit::{linked_worktree, opted_in};
    use crate::librarian::tools::get_derived::opens_of;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
    use crate::librarian::tools::{LibrarianRecoverableError, TestToolContextBuilder};
    use std::path::Path;
    use std::sync::Arc;

    fn row(id: &str, abs_path: String) -> crate::librarian::catalog::artifact::ArtifactRow {
        TestArtifactRowBuilder::new(id)
            .with_abs_path(abs_path)
            .build()
    }

    fn abs(root: &Path, rel: &str) -> String {
        format!("{}/{rel}", root.display())
    }

    /// A context in `root` that does NOT read the derived index, its old catalog holding `rows`.
    fn old_only_ctx(root: &Path) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(plain(root)))
            .build()
    }

    /// With no derived checkout the subject is the old catalog's, `id` as given, and the closure
    /// does not run: the path is not even opened as a derived index.
    #[tokio::test]
    async fn with_subject_with_no_derived_checkout_is_the_old_catalog() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = old_only_ctx(&root);
        assert!(
            crate::librarian::tools::derived_checkout(&ctx)
                .unwrap()
                .is_none(),
            "precondition: the context does not read the derived index"
        );
        for text in ["plan", " [[plan]]", "0123456789abcdef"] {
            let before = opens_of(&root);
            let got = with_subject(&ctx, text, |_, _, _| -> Result<()> {
                panic!("the closure must not run on the old catalog's path")
            })
            .await
            .unwrap();
            assert_eq!(got, Read::OldCatalog(text.to_string()), "{text:?}");
            assert_eq!(opens_of(&root), before, "{text:?}: the index was opened");
        }
    }

    /// One call opens the index once, for the resolution and the read together; a second call
    /// opens it once more.
    #[tokio::test]
    async fn with_subject_opens_the_index_once_per_call() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = derived_ctx(plain(&root), &[]);
        assert_eq!(opens_of(&root), 0, "precondition: nothing has opened it");

        let got = with_subject(&ctx, "plan", |fresh, target, _| {
            Ok((
                target.rel_path.clone(),
                crate::librarian::derived::query::documents(&fresh.conn)?.len(),
            ))
        })
        .await
        .unwrap();
        assert_eq!(
            got,
            Read::Derived {
                value: ("docs/plan.md".to_string(), 1),
                target: ReadTarget {
                    rel_path: "docs/plan.md".to_string(),
                    old_id: id_at(&root, "docs/plan.md"),
                    hex_input: false,
                },
            }
        );
        assert_eq!(opens_of(&root), 1, "one call, one open");

        with_subject(&ctx, "[[plan]]", |_, _, _| Ok(()))
            .await
            .unwrap();
        assert_eq!(opens_of(&root), 2, "the next call opens its own");
    }

    /// The closure gets the old ids of the session, read once: in a linked-worktree session the
    /// worktree's row where the old catalog holds one, else the main checkout's id.
    #[tokio::test]
    async fn with_subject_hands_the_closure_the_old_ids() {
        let (_tmp, main, wt, project) =
            linked_worktree(&[("docs/plan.md", "# Plan\n"), ("docs/b.md", "# B\n")]);
        let b_wt = id_at(&wt, "docs/b.md");
        let ctx = derived_ctx(project, &[row(&b_wt, abs(&wt, "docs/b.md"))]);

        let got = with_subject(&ctx, "plan", |_, target, ids| {
            Ok((
                target.old_id.clone(),
                ids.id_for("docs/plan.md"),
                ids.id_for("docs/b.md"),
            ))
        })
        .await
        .unwrap();
        let Read::Derived { value, target } = got else {
            panic!("a key of the index reads the index: {got:?}");
        };
        assert_eq!(
            value,
            (
                id_at(&main, "docs/plan.md"),
                id_at(&main, "docs/plan.md"),
                b_wt,
            ),
            "the worktree's row for a forked document, the main checkout's id for the rest"
        );
        assert_eq!(target.rel_path, "docs/plan.md");
    }

    /// An error of the closure is a recoverable refusal carrying its outermost message only; a
    /// refusal of the closure passes through unchanged.
    #[tokio::test]
    async fn with_subject_turns_a_closure_error_into_a_refusal_with_the_outer_message() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = derived_ctx(plain(&root), &[]);

        let err = with_subject(&ctx, "plan", |_, _, _| -> Result<()> {
            Err(anyhow::anyhow!("an inner cause at /abs/path").context("reading the rows failed"))
        })
        .await
        .expect_err("the closure failed");
        let refusal = err
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("a recoverable refusal, got: {err:#}"));
        assert!(
            refusal.message.contains("reading the rows failed"),
            "{}",
            refusal.message
        );
        assert!(
            !refusal.message.contains("/abs/path"),
            "the inner cause leaked: {}",
            refusal.message
        );

        let err = with_subject(&ctx, "plan", |_, _, _| -> Result<()> {
            Err(LibrarianRecoverableError::new("my own refusal"))
        })
        .await
        .expect_err("the closure refused");
        assert_eq!(
            err.downcast_ref::<LibrarianRecoverableError>()
                .unwrap()
                .message,
            "my own refusal"
        );
    }

    /// A 16-hex id follows `resolve_for_read`, not the old resolver: `resolve_doc_refs` passes a hex
    /// id through for both, but over the index a hex id with no old row and no derived match, or a
    /// row inside the checkout the index neither holds nor skips, is refused naming the checkout;
    /// a row outside both roots is the old catalog's; a row of a document of the index resolves
    /// with `hex_input` set.
    #[tokio::test]
    async fn a_hex_id_follows_resolve_for_read_not_the_old_resolver() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let plan = id_at(&root, "docs/plan.md");
        let gone = id_at(&root, "docs/gone.md");
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = id_at(elsewhere.path(), "docs/x.md");
        let unknown = "0123456789abcdef";
        let ctx = derived_ctx(
            plain(&root),
            &[
                row(&plan, abs(&root, "docs/plan.md")),
                row(&gone, abs(&root, "docs/gone.md")),
                row(&outside, abs(elsewhere.path(), "docs/x.md")),
            ],
        );

        // The old resolver reads a hex id as it is, so it cannot refuse any of them.
        let old = old_only_ctx(&root);
        for hex in [plan.as_str(), gone.as_str(), outside.as_str(), unknown] {
            let mut args = serde_json::json!({"action": "event_list", "id": hex});
            super::super::doc_ref::resolve_doc_refs(&old, &mut args).unwrap();
            assert_eq!(args["id"], hex, "the old resolver passes a hex id through");
        }

        match with_subject(&ctx, &plan, |_, _, _| Ok(())).await.unwrap() {
            Read::Derived { target, .. } => {
                assert_eq!(target.rel_path, "docs/plan.md");
                assert!(target.hex_input);
                assert_eq!(target.old_id, plan);
            }
            other => panic!("a hex id of a document of the index reads the index: {other:?}"),
        }
        assert_eq!(
            with_subject(&ctx, &outside, |_, _, _| Ok(()))
                .await
                .unwrap(),
            Read::OldCatalog(outside.clone()),
            "a row outside both roots is the old catalog's"
        );
        for hex in [gone.as_str(), unknown] {
            let err = with_subject(&ctx, hex, |_, _, _| Ok(()))
                .await
                .expect_err("the checkout does not hold it");
            let refusal = err
                .downcast_ref::<LibrarianRecoverableError>()
                .unwrap_or_else(|| panic!("a recoverable refusal, got: {err:#}"));
            assert_eq!(
                refusal.message,
                format!(
                    "`id`: the document with id `{hex}` is not among this checkout's committed \
                     files and working tree"
                )
            );
        }
    }
}
