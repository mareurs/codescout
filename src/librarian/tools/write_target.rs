//! The write-key resolver of the `doc` writes that address an existing document (E6a-R2, R3).
//!
//! [`resolve_for_write`] turns the text of a key field (a key or `[[repo/key]]`) into the document a
//! write changes, over the derived index of the session's checkout: it is [`resolve_for_read`] over
//! an index just refreshed by [`read_fresh`], plus the checks a write needs that a read does not. It
//! never reads an old-catalog row for a key, a path, a kind or a status.
//!
//! The answer is a [`WriteTarget`] for a document the index holds, whose file is
//! `<git root>/<rel_path>` in the session's own checkout (a linked-worktree session resolves in its
//! worktree and forks nothing, E6a-R3). A 16-hex id is refused in every field
//! ([`hex_refusal`](super::doc_ref::hex_refusal), H1): the index is the one store a write resolves
//! over, and a key names its documents. A refusal is a [`LibrarianRecoverableError`] led by the
//! field that names no absolute path and never names `reindex` (E4a-R10): a hex id, a shared key, a
//! key no document of the checkout has, a document the working tree deleted, a link or a file that
//! is not UTF-8, a file that is not a regular file. A derived index that cannot be read is a refusal
//! too and never a fallback to another store (E6a-R1): a fallback would mix stores.
//!
//! A document the index holds with no key (its file name gives none) has no input that names it
//! (K2): the refusal of its path says to rename the file.

use std::path::{Path, PathBuf};

use anyhow::Result;

use super::doc_ref::{classify, resolve_for_read, ReadResolution};
use super::get_derived::read_fresh;
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::Fresh;
use crate::librarian::identity::grammar::Reference;

/// The document a derived write changes, resolved by [`resolve_for_write`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WriteTarget {
    /// The document's path relative to the session's git root, as the index holds it.
    pub rel_path: String,
    /// `<git root>/<rel_path>`: the file the write changes. The session's own checkout, so in a
    /// linked-worktree session the worktree's file and never the main checkout's (E6a-R3).
    pub abs_path: PathBuf,
    /// The document's key, `None` when its file name gives none (the index holds such a
    /// document, and no input names it). Mirrors `row.key`.
    pub key: Option<String>,
    /// The index's row of the document, as of the refresh the resolver ran.
    pub row: query::DocumentRow,
    /// The id by which the old catalog's facts about the document are read ([`old_id_for`]
    /// semantics, E4a-R8): in a worktree session the id of the path under the main checkout, unless
    /// the old catalog holds a row under the worktree.
    ///
    /// [`old_id_for`]: super::doc_ref::old_id_for
    pub old_id: String,
}

impl WriteTarget {
    /// The names a derived write's answer gives this document (E4c2-R3, R6, E6b-R26): its `key`
    /// and `rel_path` ([`super::written_names`]); the index's names when no managed root holds the
    /// file.
    pub(crate) fn names(&self, ctx: &ToolContext) -> super::derived_read::DocNames {
        super::written_names(ctx, &self.abs_path).unwrap_or_else(|| {
            super::derived_read::DocNames::new(self.rel_path.clone(), self.key.clone())
        })
    }
}

/// `out`, the answer of a derived write to the document named `names`: a bare status string
/// becomes `{"status": …}`, then `key` and `rel_path` are added (K3: never a 16-hex `id`). A plain
/// `link` hands it the bare `"ok"` of a no-echo write.
pub(crate) fn name_answer(
    names: &super::derived_read::DocNames,
    out: serde_json::Value,
) -> serde_json::Value {
    let mut out = match out {
        serde_json::Value::String(status) => serde_json::json!({ "status": status }),
        other => other,
    };
    if let Some(obj) = out.as_object_mut() {
        names.put(obj);
    }
    out
}

/// Resolve the text of the key field `field` for a write of the session's checkout, whose project
/// is `project` ([`derived_checkout_for_write`](super::derived_checkout_for_write)).
///
/// [`classify`] first, then the index is opened and refreshed by [`read_fresh`] (no catalog lock
/// held across it, E4a-R20) and the text is resolved over it by [`resolve_in`]:
///
/// - a document of the index resolves to its [`WriteTarget`] once its file is a regular file on
///   disk, with or without a key;
/// - a 16-hex id is refused ([`classify`]);
/// - a key that names no document of the checkout, several, or a document the working tree
///   deleted is refused naming the cause.
///
/// A derived index that cannot be opened or refreshed is a refusal (E6a-R1): a fallback would mix
/// stores.
pub(crate) async fn resolve_for_write(
    ctx: &ToolContext,
    project: &CurrentProject,
    field: &str,
    text: &str,
) -> Result<WriteTarget> {
    classify(field, text)?;
    let fresh = read_fresh(project, Ok).await?;
    resolve_in(ctx, project, &fresh, field, text)
}

/// Resolve each `(field, text)` of `refs` as [`resolve_in`] does, over one index read, and hand that
/// read back for the caller's further lookups. Every text is classified before the index is read;
/// a refusal is the first refused ref's, led by its field (a refusal of the classification comes
/// before one of the index).
pub(crate) async fn resolve_many(
    ctx: &ToolContext,
    project: &CurrentProject,
    refs: &[(&str, &str)],
) -> Result<(Fresh, Vec<WriteTarget>)> {
    for (field, text) in refs {
        classify(field, text)?;
    }
    let fresh = read_fresh(project, Ok).await?;
    let resolutions = refs
        .iter()
        .map(|(field, text)| resolve_in(ctx, project, &fresh, field, text))
        .collect::<Result<Vec<_>>>()?;
    Ok((fresh, resolutions))
}

/// [`resolve_for_write`] over the index read `fresh` the caller holds: the text of `field` is
/// classified and resolved by [`resolve_for_read`], plus the checks a write needs.
pub(crate) fn resolve_in(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: &Fresh,
    field: &str,
    text: &str,
) -> Result<WriteTarget> {
    let reference = classify(field, text)?;
    let resolution = resolve_for_read(ctx, project, fresh, field, text)
        .map_err(|e| name_a_deleted_document(field, &reference, fresh, e))?;
    let ReadResolution::Checkout(target) = resolution;
    let Some(row) = query::document_at(&fresh.conn, &target.rel_path)? else {
        anyhow::bail!(
            "internal: the write target `{}` is not a document of the derived index",
            target.rel_path
        );
    };
    let abs_path = project.git_root.join(&target.rel_path);
    refuse_unless_regular_file(field, &target.rel_path, &abs_path)?;
    Ok(WriteTarget {
        rel_path: target.rel_path,
        abs_path,
        key: row.key.clone(),
        row,
        old_id: target.old_id,
    })
}

/// What a `delete` names ([`resolve_for_delete`]): a [`WriteTarget`] as every write gets, or a
/// document of the checkout whose working-tree file is gone.
// One value lives per call and is matched at once, so the size of the `Write` variant costs
// nothing worth a `Box` in every caller's pattern.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DeleteResolution {
    /// What [`resolve_for_write`] answers.
    Write(WriteTarget),
    /// A document of the session's checkout whose file is not on disk: a committed document the
    /// working tree deleted, named by its key. `delete` drops the row at `<git root>/<rel_path>`,
    /// the stale-row repair (E6b-R25).
    Gone {
        rel_path: String,
        key: Option<String>,
    },
}

/// Resolve the text of the key field `field` for a `delete` of the session's checkout: what
/// [`resolve_for_write`] answers, except that a refusal for a document whose working-tree file is
/// gone is [`DeleteResolution::Gone`] (E6b-R25), so `delete` can drop its stale row. Gone means the
/// file at `<git root>/<rel_path>` is not on disk and an unqualified key names exactly one document
/// (a committed document the working tree deleted, or the one holder the index saw before its file
/// went). Every other refusal is [`resolve_for_write`]'s, unchanged. A key is never resolved from
/// an old row.
pub(crate) async fn resolve_for_delete(
    ctx: &ToolContext,
    project: &CurrentProject,
    field: &str,
    text: &str,
) -> Result<DeleteResolution> {
    let reference = classify(field, text)?;
    let fresh = read_fresh(project, Ok).await?;
    let refusal = match resolve_in(ctx, project, &fresh, field, text) {
        Ok(resolution) => return Ok(DeleteResolution::Write(resolution)),
        Err(e) if e.downcast_ref::<LibrarianRecoverableError>().is_some() => e,
        Err(e) => return Err(e),
    };
    let gone_file = |rel: &str| {
        matches!(
            std::fs::symlink_metadata(project.git_root.join(rel)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound
        )
    };
    let candidate: Option<(String, Option<String>)> = match &reference {
        Reference::File { repo: None, key } => {
            let live = query::documents_with_key(&fresh.conn, key.as_str())?;
            let deleted = query::deleted_with_key(&fresh.conn, key.as_str())?;
            match (live.as_slice(), deleted.as_slice()) {
                ([], [rel]) | ([rel], []) => Some((rel.clone(), Some(key.as_str().to_string()))),
                _ => None,
            }
        }
        _ => None,
    };
    match candidate {
        Some((rel_path, key)) if gone_file(&rel_path) => {
            Ok(DeleteResolution::Gone { rel_path, key })
        }
        _ => Err(refusal),
    }
}

/// `refusal` led by `field`, as every refusal of the resolvers is.
fn refused(field: &str, message: String) -> anyhow::Error {
    LibrarianRecoverableError::new(format!("`{field}`: {message}"))
}

/// A key that no document of the index holds, while the working-tree layer deletes a committed
/// document with that key: the refusal `resolve_for_read` gave ("no document has the key") reads
/// as if the document never existed, so it says what happened. Any other refusal, and any error
/// of the extra reads, is `e` unchanged.
fn name_a_deleted_document(
    field: &str,
    reference: &Reference,
    fresh: &Fresh,
    e: anyhow::Error,
) -> anyhow::Error {
    let Reference::File { key, .. } = reference else {
        return e;
    };
    if e.downcast_ref::<LibrarianRecoverableError>().is_none() {
        return e;
    }
    let live = query::documents_with_key(&fresh.conn, key.as_str());
    let deleted = query::deleted_with_key(&fresh.conn, key.as_str());
    match (live, deleted) {
        (Ok(live), Ok(deleted)) if live.is_empty() && !deleted.is_empty() => {
            let named: Vec<String> = deleted.iter().map(|path| format!("`{path}`")).collect();
            refused(
                field,
                format!(
                    "the document with the key `{key}` is deleted in this checkout's working \
                     tree ({}); restore the file to write it",
                    named.join(", ")
                ),
            )
        }
        _ => e,
    }
}

/// The file of a resolved document is a regular file on disk: the index lags a file that goes
/// between its refresh and this check, and a link is not a document of the index at all.
fn refuse_unless_regular_file(field: &str, rel_path: &str, abs_path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(abs_path) {
        Ok(meta) if meta.file_type().is_file() => Ok(()),
        Ok(_) => Err(refused(
            field,
            format!("`{rel_path}` is not a regular file, so this call cannot use it"),
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(refused(
            field,
            format!("the file `{rel_path}` is deleted in this checkout's working tree"),
        )),
        Err(e) => Err(refused(
            field,
            format!("the file `{rel_path}` cannot be inspected ({:?})", e.kind()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::testkit::{linked_worktree, opted_in};
    use crate::librarian::preview::row::{ArtifactRow, TestArtifactRowBuilder};
    use crate::librarian::tools::derived_checkout_for_write;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};

    /// A row of the old catalog whose file is `<root>/<rel>`, spelled as the indexer stores it.
    fn row_at(root: &Path, rel: &str) -> ArtifactRow {
        TestArtifactRowBuilder::new(&id_at(root, rel))
            .with_abs_path(format!("{}/{rel}", root.display()))
            .build()
    }

    /// A context reading the derived index of the plain checkout at `root`, its old catalog empty.
    fn ctx_in(root: &Path) -> ToolContext {
        derived_ctx(plain(root), &[])
    }

    async fn resolve(ctx: &ToolContext, text: &str) -> Result<WriteTarget> {
        let project = ctx.current_project.as_deref().unwrap();
        resolve_for_write(ctx, project, "id", text).await
    }

    async fn target_of(ctx: &ToolContext, text: &str) -> WriteTarget {
        match resolve(ctx, text).await {
            Ok(target) => target,
            other => panic!("{text}: expected a derived target, got {other:?}"),
        }
    }

    /// The message of the recoverable refusal `resolve` gave.
    async fn refusal(ctx: &ToolContext, text: &str) -> String {
        let err = resolve(ctx, text)
            .await
            .expect_err("the write must be refused");
        err.downcast::<LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("{text}: a refusal must be recoverable, got: {e:#}"))
            .message
    }

    #[tokio::test]
    async fn a_key_resolves_to_its_checkout_path() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n"), ("docs/other.md", "# O\n")]);
        let ctx = ctx_in(&root);

        for text in ["plan", "[[plan]]", " [[plan]] "] {
            let target = target_of(&ctx, text).await;
            assert_eq!(target.rel_path, "docs/plan.md", "{text}");
            assert_eq!(target.abs_path, root.join("docs/plan.md"), "{text}");
            assert_eq!(target.key.as_deref(), Some("plan"), "{text}");
            assert_eq!(target.row.rel_path, "docs/plan.md", "{text}");
            assert_eq!(target.old_id, id_at(&root, "docs/plan.md"), "{text}");
        }
    }

    /// H1: the hex id of a document of the index is refused with the one hex refusal, with the old
    /// catalog's row and without it, before the index is read.
    // mutation: resolve a hex id through the old row again.
    #[tokio::test]
    async fn a_hex_id_is_refused_with_its_row_and_without() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let hex = id_at(&root, "docs/plan.md");
        let with_row = derived_ctx(plain(&root), &[row_at(&root, "docs/plan.md")]);
        for ctx in [&with_row, &ctx_in(&root)] {
            let err = resolve(ctx, &hex).await.expect_err("a hex id is refused");
            let refusal = err
                .downcast::<LibrarianRecoverableError>()
                .expect("a recoverable refusal");
            assert_eq!(refusal.kind, Some(crate::tools::RefusalKind::HexId));
            assert_eq!(
                refusal.message,
                crate::librarian::tools::doc_ref::hex_refusal("id").message
            );
        }
    }

    /// K2: a document the index holds whose file name gives no key has no input that names it: its
    /// hex id is refused with the hex refusal, and its path with the path refusal, which names the
    /// path and says to rename the file.
    // mutation: drop "rename the file" from `classify`'s path refusal.
    #[tokio::test]
    async fn a_keyless_document_refusal_says_rename_the_file() {
        let (_tmp, root) = opted_in(&[("docs/Bad_Name.md", "# Bad\n"), ("docs/plan.md", "# P\n")]);
        let fresh = crate::librarian::derived::reader::open_fresh(&root).unwrap();
        assert_eq!(
            query::document_at(&fresh.conn, "docs/Bad_Name.md")
                .unwrap()
                .expect("precondition: the index holds the document")
                .key,
            None,
            "precondition: it has no key"
        );
        let ctx = ctx_in(&root);

        let by_path = refusal(&ctx, "docs/Bad_Name.md").await;
        assert!(
            by_path.starts_with("`id`") && by_path.contains("\"docs/Bad_Name.md\""),
            "names the path: {by_path}"
        );
        assert!(by_path.contains("rename the file"), "{by_path}");
        assert!(!by_path.contains('\n'), "one line: {by_path}");
        let by_stem = refusal(&ctx, "Bad_Name").await;
        assert!(
            by_stem.contains("`Bad_Name.md` has no key until it is renamed"),
            "{by_stem}"
        );
        let by_hex = refusal(&ctx, &id_at(&root, "docs/Bad_Name.md")).await;
        assert_eq!(
            by_hex,
            crate::librarian::tools::doc_ref::hex_refusal("id").message
        );
    }

    #[tokio::test]
    async fn a_shared_key_is_refused_naming_each_holder() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# A\n"), ("notes/plan.md", "# B\n")]);
        let ctx = ctx_in(&root);
        let before = std::fs::read(root.join("docs/plan.md")).unwrap();

        let msg = refusal(&ctx, "[[plan]]").await;
        assert!(msg.starts_with("`id`: "), "{msg}");
        assert!(
            msg.contains("`docs/plan.md`") && msg.contains("`notes/plan.md`"),
            "{msg}"
        );
        assert!(msg.contains("rename one of them"), "{msg}");
        assert_eq!(std::fs::read(root.join("docs/plan.md")).unwrap(), before);
    }

    #[tokio::test]
    async fn a_deleted_working_tree_file_is_refused() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n"), ("docs/other.md", "# O\n")]);
        std::fs::remove_file(root.join("docs/plan.md")).unwrap();
        let ctx = derived_ctx(plain(&root), &[row_at(&root, "docs/plan.md")]);

        let by_key = refusal(&ctx, "[[plan]]").await;
        assert!(
            by_key.starts_with("`id`: ") && by_key.contains("deleted"),
            "{by_key}"
        );
        assert!(by_key.contains("`docs/plan.md`"), "{by_key}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_file_on_disk_the_index_does_not_hold_is_refused() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        // A git-ignored markdown file, and a symlink the working tree adds.
        std::fs::write(root.join(".git/info/exclude"), "docs/secret.md\n").unwrap();
        std::fs::write(root.join("docs/secret.md"), "# Secret\n").unwrap();
        std::os::unix::fs::symlink("plan.md", root.join("docs/linked.md")).unwrap();
        let ctx = derived_ctx(
            plain(&root),
            &[
                row_at(&root, "docs/secret.md"),
                row_at(&root, "docs/linked.md"),
            ],
        );
        let fresh = crate::librarian::derived::reader::open_fresh(&root).unwrap();
        assert!(
            !query::is_skipped(&fresh.conn, "docs/secret.md").unwrap()
                && query::document_at(&fresh.conn, "docs/secret.md")
                    .unwrap()
                    .is_none(),
            "precondition: the index holds nothing for the ignored file"
        );
        assert!(
            query::is_skipped(&fresh.conn, "docs/linked.md").unwrap()
                && !query::is_outside_key_space(&fresh.conn, "docs/linked.md").unwrap(),
            "precondition: the index keeps the link in `skipped` for a reason of its own"
        );

        // By key, neither is a document of the checkout.
        for key in ["secret", "linked"] {
            let msg = refusal(&ctx, key).await;
            assert!(
                msg.contains("no committed or working-tree document"),
                "{key}: {msg}"
            );
        }
    }

    #[tokio::test]
    async fn a_key_outside_the_key_space_is_refused_with_the_reason() {
        let (_tmp, root) = opted_in(&[
            (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
            ("contrib/vendor.md", "# Vendor\n"),
            ("docs/plan.md", "# Plan\n"),
        ]);
        let ctx = ctx_in(&root);

        let msg = refusal(&ctx, "vendor").await;
        assert!(
            msg.starts_with("`id`: ")
                && msg.contains("outside the key space")
                && msg.contains(".codescout/key-space.toml"),
            "{msg}"
        );
    }

    /// One index read answers each ref as `resolve_for_write` answers it alone; the index read is
    /// handed back. A 16-hex id among the refs refuses the whole call, led by its field (H1).
    #[tokio::test]
    async fn resolve_many_answers_what_resolve_for_write_answers_for_each_ref() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n"), ("docs/other.md", "# O\n")]);
        let ctx = ctx_in(&root);
        let project = ctx.current_project.as_deref().unwrap();
        let refs = [("src_id", "plan"), ("dst_id", "[[other]]")];

        let (fresh, many) = resolve_many(&ctx, project, &refs).await.unwrap();

        let mut alone = Vec::new();
        for (field, text) in refs {
            alone.push(resolve_for_write(&ctx, project, field, text).await.unwrap());
        }
        assert_eq!(many, alone);
        assert_eq!(many[0].rel_path, "docs/plan.md");
        assert!(
            query::document_at(&fresh.conn, "docs/plan.md")
                .unwrap()
                .is_some(),
            "the index read is handed back for further lookups"
        );

        let with_hex = [
            ("src_id", "plan"),
            ("dst_id", "[[other]]"),
            ("id", "0123456789abcdef"),
        ];
        let Err(err) = resolve_many(&ctx, project, &with_hex).await else {
            panic!("a hex id is refused");
        };
        let msg = err
            .downcast::<LibrarianRecoverableError>()
            .expect("a recoverable refusal")
            .message;
        assert_eq!(
            msg,
            crate::librarian::tools::doc_ref::hex_refusal("id").message
        );
    }

    #[tokio::test]
    async fn resolve_many_refuses_led_by_the_first_refused_field() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = ctx_in(&root);
        let project = ctx.current_project.as_deref().unwrap();

        for refs in [
            [
                ("src_id", "plan"),
                ("dst_id", "nothing-has-this"),
                ("also", "nor-this"),
            ],
            [
                ("src_id", "plan"),
                ("dst_id", "0123456789ABCDEF"),
                ("also", "nothing-has-this"),
            ],
        ] {
            let Err(err) = resolve_many(&ctx, project, &refs).await else {
                panic!("{refs:?}: a ref is refused");
            };
            let msg = err
                .downcast::<LibrarianRecoverableError>()
                .expect("a recoverable refusal")
                .message;
            assert!(msg.starts_with("`dst_id`"), "{refs:?}: {msg}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn refusals_name_neither_reindex_nor_an_absolute_path() {
        let (tmp, root) = opted_in(&[
            (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
            ("contrib/vendor.md", "# Vendor\n"),
            ("docs/plan.md", "# A\n"),
            ("notes/plan.md", "# B\n"),
            ("docs/gone.md", "# Gone\n"),
        ]);
        std::fs::remove_file(root.join("docs/gone.md")).unwrap();
        std::fs::write(root.join(".git/info/exclude"), "docs/secret.md\n").unwrap();
        std::fs::write(root.join("docs/secret.md"), "# Secret\n").unwrap();
        std::os::unix::fs::symlink("../notes/plan.md", root.join("docs/linked.md")).unwrap();
        let ctx = derived_ctx(
            plain(&root),
            &[
                row_at(&root, "docs/secret.md"),
                row_at(&root, "docs/linked.md"),
                row_at(&root, "docs/gone.md"),
            ],
        );

        let mut texts = vec![
            "plan".to_string(),
            "vendor".to_string(),
            "gone".to_string(),
            "nothing-has-this".to_string(),
            "[[other/plan]]".to_string(),
            "docs/plan.md".to_string(),
            "0123456789ABCDEF".to_string(),
            "[[plan:F-1]]".to_string(),
            "fedcba9876543210".to_string(),
        ];
        for rel in ["docs/secret.md", "docs/linked.md", "docs/gone.md"] {
            texts.push(id_at(&root, rel));
        }
        for text in texts {
            let msg = refusal(&ctx, &text).await;
            assert!(!msg.contains("reindex"), "{text}: {msg}");
            for path in [root.as_path(), tmp.path()] {
                assert!(
                    !msg.contains(&path.display().to_string()),
                    "{text} names an absolute path: {msg}"
                );
            }
        }
    }

    #[tokio::test]
    async fn a_worktree_session_gets_the_worktrees_own_path() {
        let (_tmp, main, wt, project) = linked_worktree(&[("docs/plan.md", "# Plan\n")]);
        std::fs::write(wt.join("docs/draft.md"), "# Draft\n").unwrap();
        let ctx = derived_ctx(project, &[]);

        let plan = target_of(&ctx, "[[plan]]").await;
        assert_eq!(plan.abs_path, wt.join("docs/plan.md"));
        assert_ne!(plan.abs_path, main.join("docs/plan.md"));
        assert_eq!(plan.rel_path, "docs/plan.md");
        // The old id is the main checkout's (E4a-R8).
        assert_eq!(plan.old_id, id_at(&main, "docs/plan.md"));
        // A file only the worktree holds resolves in the worktree.
        let draft = target_of(&ctx, "draft").await;
        assert_eq!(draft.abs_path, wt.join("docs/draft.md"));
        assert!(!main.join("docs/draft.md").exists());
    }
    /// The check after the index's refresh: a file gone since, and a path that is not a regular
    /// file, are refused naming the relative path.
    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_a_regular_file_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("plan.md"), "# Plan\n").unwrap();
        std::fs::create_dir(dir.join("folder.md")).unwrap();
        std::os::unix::fs::symlink("plan.md", dir.join("linked.md")).unwrap();

        assert!(refuse_unless_regular_file("id", "plan.md", &dir.join("plan.md")).is_ok());
        for (rel, what) in [
            ("gone.md", "is deleted"),
            ("folder.md", "is not a regular file"),
            ("linked.md", "is not a regular file"),
        ] {
            let msg = refuse_unless_regular_file("id", rel, &dir.join(rel))
                .expect_err(rel)
                .downcast::<LibrarianRecoverableError>()
                .expect("a refusal is recoverable")
                .message;
            assert!(
                msg.starts_with("`id`: ") && msg.contains(rel) && msg.contains(what),
                "{rel}: {msg}"
            );
            assert!(!msg.contains(&dir.display().to_string()), "{msg}");
        }
    }

    #[tokio::test]
    async fn a_broken_index_refuses_and_never_falls_back() {
        use crate::librarian::tools::testfixture::{break_derived_index, BROKEN_INDEX_REFUSAL};

        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        // The old catalog holds the document's row: a fallback would write through it.
        let ctx = derived_ctx(plain(&root), &[row_at(&root, "docs/plan.md")]);
        break_derived_index(&root);

        assert!(
            derived_checkout_for_write(&ctx).is_ok(),
            "the guard reads the opt-in, not the index"
        );
        let msg = refusal(&ctx, "[[plan]]").await;
        assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{msg}");
    }

    #[test]
    fn a_worktree_session_is_guarded_on_its_own_root() {
        let (_tmp, _main, wt, project) = linked_worktree(&[("docs/a.md", "# A\n")]);
        let ctx = derived_ctx(project, &[]);
        assert_eq!(derived_checkout_for_write(&ctx).unwrap().git_root, wt);
    }
}
