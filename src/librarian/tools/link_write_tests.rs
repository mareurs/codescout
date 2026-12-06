//! A catalogued path that is a symbolic link must never be written THROUGH.
//!
//! Every librarian writer takes its target from the catalog (`row.abs_path`) or from a
//! frontmatter declaration, never from a caller-supplied path that a write classifier saw, so
//! none of them is covered by `validate_write_path`. `std::fs::write` follows a leaf link, and
//! a catalogued row can be one: the indexer no longer catalogs a link out of the repository (the
//! read door refuses it), but a pulled commit can turn a catalogued file into a link, so a row can
//! point anywhere the repo's author likes (`derived_outward_link` builds exactly that state). These tests are the measured form of
//! `docs/issues/2026-10-17-doc-update-writes-through-a-catalogued-symlink-and-rewrites-a-file-outside-the-root.md`
//! and its sibling sites. The `doc(create)` forms live in `create.rs`'s own tests.
//!
//! Every fixture is under `TempDir`s and the "victim" lives in a SEPARATE `TempDir` bound to a
//! local (an inline temporary would be dropped at the end of its statement and leave the link
//! dangling, which is a different world from the one asserted). Unix-only: Windows needs
//! elevation to create links.
#![cfg(unix)]

use super::{event_create, mv, update, ToolContext};
use serde_json::json;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const VICTIM: &str = "---\nkind: spec\nstatus: draft\ntitle: T\n---\n\nbody\n";

/// A project root on an opted-in checkout, for the `doc(update)` tests (E7c-1):
/// `outward.md` is a committed file, then replaced by a link to a document in a SEPARATE directory.
/// Returns the outside dir and the checkout's temp dir (kept alive), the checkout root, the context,
/// the victim path and the hex id of the link's path.
fn derived_outward_link(
    victim_text: &str,
) -> (TempDir, TempDir, PathBuf, ToolContext, PathBuf, String) {
    derived_outward_link_beside(victim_text, &[])
}

/// [`derived_outward_link`] in a checkout that also holds the committed `others`.
fn derived_outward_link_beside(
    victim_text: &str,
    others: &[(&str, &str)],
) -> (TempDir, TempDir, PathBuf, ToolContext, PathBuf, String) {
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("elsewhere.md");
    std::fs::write(&victim, victim_text).unwrap();
    let mut files = vec![("outward.md", victim_text)];
    files.extend_from_slice(others);
    let (tmp, root) = crate::librarian::derived::testkit::opted_in(&files);
    let link = root.join("outward.md");
    let id = id_at(&root, "outward.md");
    let ctx = derived_ctx(plain(&root));
    std::fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&victim, &link).unwrap();
    // `tmp` is the checkout's parent: the checkout is `<tmp>/checkout`.
    (outside, tmp, root, ctx, victim, id)
}

fn assert_victim_untouched(victim: &Path, link: &Path, text: &str) {
    assert_eq!(
        std::fs::read_to_string(victim).unwrap(),
        text,
        "the file the link points at, outside the root, must be byte-identical"
    );
    assert!(
        std::fs::symlink_metadata(link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "a refused write must leave the link in place"
    );
}

#[tokio::test]
async fn doc_update_refuses_to_write_through_a_catalogued_link_to_a_file_outside_the_root() {
    let (_outside, _tmp, root, ctx, victim, _id) = derived_outward_link(VICTIM);
    let link = root.join("outward.md");

    let err = update::call(&ctx, json!({"id": "outward", "patch": {"status": "fixed"}}))
        .await
        .expect_err("an update through an outward link must be refused");

    let msg = format!("{err:#}");
    assert!(
        msg.contains("no committed or working-tree document of this checkout has the key"),
        "the index holds no document for a link: {msg}"
    );
    assert_victim_untouched(&victim, &link, VICTIM);
}

/// The control the refusal must not break: a regular in-root file updates normally. Without
/// it, "refuse every update" passes the test above.
#[tokio::test]
async fn doc_update_still_writes_a_regular_file_in_the_root() {
    let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("plain.md", VICTIM)]);
    let ctx = crate::librarian::tools::testfixture::derived_ctx(
        crate::librarian::tools::testfixture::plain(&root),
    );
    update::call(&ctx, json!({"id": "plain", "patch": {"status": "fixed"}}))
        .await
        .unwrap();
    let on_disk = std::fs::read_to_string(root.join("plain.md")).unwrap();
    assert!(on_disk.contains("status: fixed"), "{on_disk}");
}

/// The in-root-target case, decided in the issue: a link whose target is INSIDE the root is
/// refused too, and the target file is updated directly: writing through the link would update the
/// target under the link's name.
///
/// Reached the way reality reaches it: commit a real file as `alias.md`, then replace it with a
/// link to `real.md`.
#[tokio::test]
async fn doc_update_refuses_a_link_that_now_points_inside_the_root_but_updates_the_target() {
    use crate::librarian::tools::testfixture::{derived_ctx, plain};
    let alias_text = "---\nkind: spec\nstatus: draft\n---\n\nold alias\n";
    let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[
        ("real.md", VICTIM),
        ("alias.md", alias_text),
    ]);
    let (real, alias) = (root.join("real.md"), root.join("alias.md"));
    let ctx = derived_ctx(plain(&root));
    std::fs::remove_file(&alias).unwrap();
    std::os::unix::fs::symlink("real.md", &alias).unwrap();

    let err = update::call(&ctx, json!({"id": "alias", "patch": {"status": "fixed"}}))
        .await
        .expect_err("a write through an in-root link is refused");
    assert!(format!("{err:#}")
        .contains("no committed or working-tree document of this checkout has the key `alias`"));
    assert_eq!(std::fs::read_to_string(&real).unwrap(), VICTIM);

    // The target, addressed directly, is the supported route.
    update::call(&ctx, json!({"id": "real", "patch": {"status": "fixed"}}))
        .await
        .unwrap();
    assert!(std::fs::read_to_string(&real)
        .unwrap()
        .contains("status: fixed"));
}

/// The `status_change` / `field_patch` writer of `event_create` and `doc(update)` refuses an
/// outward link: it writes no byte through it.
#[tokio::test]
async fn a_frontmatter_field_write_refuses_a_catalogued_link_to_a_file_outside_the_root() {
    let (_outside, _tmp, root, ctx, victim, _id) = derived_outward_link(VICTIM);
    let link = root.join("outward.md");

    let err =
        match update::write_field_to_file(&ctx, &link, "outward.md", "status", &json!("fixed")) {
            Ok(_) => panic!("the field_patch writer must refuse an outward link"),
            Err(e) => e,
        };

    assert!(format!("{err:#}").contains("symbolic link"), "{err:#}");
    assert_victim_untouched(&victim, &link, VICTIM);
}

/// Same writer, reached the way an agent reaches it: a `field_patch` event on the document. Pins
/// that the event tool does not swallow the refusal and record an event for a change that never
/// happened: the resolver refuses the link before any writer runs.
#[tokio::test]
async fn a_field_patch_event_on_a_catalogued_outward_link_fails_and_leaves_the_victim() {
    let (_outside, _tmp, root, ctx, victim, _id) = derived_outward_link(VICTIM);
    let link = root.join("outward.md");

    let res = event_create::call(
        &ctx,
        json!({"artifact_id": "outward", "kind": "field_patch",
               "payload": {"field": "status", "to": "fixed"}}),
    )
    .await;

    let err = res.expect_err("the event must not succeed");
    assert!(
        format!("{err:#}").contains("no committed or working-tree document of this checkout"),
        "{err:#}"
    );
    assert_victim_untouched(&victim, &link, VICTIM);
}

/// `doc(move)` resolves its document over the derived index, which holds no link: a catalogued
/// outward link is refused up front by the hex id of its path (and by key), nothing is renamed, and
/// the victim keeps its bytes. The refusal names why, and no path.
#[tokio::test]
async fn doc_move_of_a_catalogued_outward_link_is_refused_and_leaves_the_link_and_its_target() {
    let victim_text = "---\nid: 0123456789abcdef\nkind: spec\nstatus: draft\n---\n\nbody\n";
    let (_outside, _tmp, root, ctx, victim, id) = derived_outward_link(victim_text);

    for handle in [id.as_str(), "outward"] {
        let err = mv::call(&ctx, json!({"id": handle, "new_rel_path": "docs/moved.md"}))
            .await
            .expect_err("a link is no document of the derived index");
        let text = format!("{err:#}");
        assert!(
            err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .is_some(),
            "{handle}: {text}"
        );
        assert!(
            !text.contains(&root.display().to_string()),
            "{handle}: names a path: {text}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(&victim).unwrap(),
        victim_text,
        "nothing wrote through the link"
    );
    assert!(
        std::fs::symlink_metadata(root.join("outward.md"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "nothing moved: the link is where it was"
    );
    assert!(!root.join("docs/moved.md").exists());
}

/// `doc(link, rel="supersedes")` flips the DESTINATION's status in its file through the same
/// frontmatter writer. Reached the way an agent reaches it: a refused write leaves no line in the
/// source and no status change behind the link.
#[tokio::test]
async fn doc_link_supersedes_does_not_flip_the_status_of_a_file_behind_a_catalogued_link() {
    const NEWER: &str = "---\nkind: spec\nstatus: draft\ntitle: N\n---\n\nb\n";
    let (_outside, _tmp, root, ctx, victim, _dst_id) =
        derived_outward_link_beside(VICTIM, &[("newer.md", NEWER)]);
    let err = super::link::call(
        &ctx,
        json!({"src_id": "newer", "dst_id": "outward", "rel": "supersedes"}),
    )
    .await
    .expect_err("superseding an artifact whose file is a link must be refused");

    assert!(
        format!("{err:#}").contains("no committed or working-tree document of this checkout"),
        "{err:#}"
    );
    assert_victim_untouched(&victim, &root.join("outward.md"), VICTIM);
    assert_eq!(
        std::fs::read_to_string(root.join("newer.md")).unwrap(),
        NEWER,
        "the source got no line"
    );
}
