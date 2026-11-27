//! A catalogued path that is a symbolic link must never be written THROUGH.
//!
//! Every librarian writer takes its target from the catalog (`row.abs_path`) or from a
//! frontmatter declaration, never from a caller-supplied path that a write classifier saw, so
//! none of them is covered by `validate_write_path`. `std::fs::write` follows a leaf link, and
//! a catalogued row can be one: the indexer no longer catalogs a link out of the repository (the
//! read door refuses it), but a pulled commit can turn a catalogued file into a link, so a row can
//! point anywhere the repo's author likes (`catalogued_outward_link` builds exactly that state). These tests are the measured form of
//! `docs/issues/2026-10-17-doc-update-writes-through-a-catalogued-symlink-and-rewrites-a-file-outside-the-root.md`
//! and its sibling sites. The `doc(create)` forms live in `create.rs`'s own tests.
//!
//! Every fixture is under `TempDir`s and the "victim" lives in a SEPARATE `TempDir` bound to a
//! local (an inline temporary would be dropped at the end of its statement and leave the link
//! dangling, which is a different world from the one asserted). Unix-only: Windows needs
//! elevation to create links.
#![cfg(unix)]

use super::{doctor, event_create, mv, update, TestToolContextBuilder, ToolContext};
use crate::librarian::catalog::{artifact, Catalog};
use crate::librarian::workspace::Root;
use serde_json::json;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const VICTIM: &str = "---\nkind: spec\nstatus: draft\ntitle: T\n---\n\nbody\n";

fn mk_ctx(root: &Path) -> ToolContext {
    TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .build()
}

fn md_rules() -> Vec<crate::librarian::classify::CompiledRule> {
    crate::librarian::classify::load_rules("[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n")
        .unwrap()
}

/// A project root holding `outward.md`, catalogued while it was a regular file and THEN replaced
/// by a link to a document in a SEPARATE directory: how such a row exists since the walk stopped
/// cataloguing outward links (the read door refuses them; a pulled commit can still turn a
/// catalogued file into one). Returns the temp dirs (kept alive), the victim path, and the link's
/// artifact id.
fn catalogued_outward_link(victim_text: &str) -> (TempDir, TempDir, ToolContext, PathBuf, String) {
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("elsewhere.md");
    std::fs::write(&victim, victim_text).unwrap();
    let root = tempfile::tempdir().unwrap();
    let link = root.path().join("outward.md");
    std::fs::write(&link, victim_text).unwrap();
    let ctx = mk_ctx(root.path());
    let ignore = globset::GlobSet::empty();
    let (report, _) = crate::librarian::indexer::index_repo_sync(
        &ctx.catalog.lock(),
        &md_rules(),
        root.path(),
        &ignore,
        false,
        false,
        false,
    )
    .unwrap();
    // The precondition the whole file rests on: the row exists before the swap.
    assert_eq!(report.added, 1, "the walk must catalog the regular file");
    std::fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&victim, &link).unwrap();
    let id = crate::librarian::ids::artifact_id_from_abs(&link);
    assert!(artifact::get(&ctx.catalog.lock(), &id).unwrap().is_some());
    (outside, root, ctx, victim, id)
}

/// [`catalogued_outward_link`] on an opted-in checkout, for the `doc(update)` tests (E7c-1):
/// `outward.md` is a committed file with an old-catalog row, then replaced by a link to a document
/// in a SEPARATE directory. Returns the outside dir and the checkout's temp dir (kept alive), the
/// checkout root, the context, the victim path and the row's id.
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
    let row = crate::librarian::catalog::artifact::TestArtifactRowBuilder::new(&id)
        .with_abs_path(link.clone())
        .with_kind("spec")
        .build();
    let ctx = derived_ctx(plain(&root), &[row]);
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
    let (_outside, _tmp, root, ctx, victim, id) = derived_outward_link(VICTIM);
    let link = root.join("outward.md");

    let err = update::call(&ctx, json!({"id": id, "patch": {"status": "fixed"}}))
        .await
        .expect_err("an update through an outward link must be refused");

    let msg = format!("{err:#}");
    assert!(
        msg.contains("a link or a file that is not UTF-8"),
        "the refusal names why: {msg}"
    );
    assert_victim_untouched(&victim, &link, VICTIM);
    // Refused BEFORE any catalog mutation: the row still says what the file said.
    let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
    assert_ne!(
        row.status, "fixed",
        "the catalog must not move on a refusal"
    );
}

/// The control the refusal must not break: a regular in-root file updates normally. Without
/// it, "refuse every update" passes the test above.
#[tokio::test]
async fn doc_update_still_writes_a_regular_file_in_the_root() {
    let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("plain.md", VICTIM)]);
    let ctx = crate::librarian::tools::testfixture::derived_ctx(
        crate::librarian::tools::testfixture::plain(&root),
        &[],
    );
    update::call(&ctx, json!({"id": "plain", "patch": {"status": "fixed"}}))
        .await
        .unwrap();
    let on_disk = std::fs::read_to_string(root.join("plain.md")).unwrap();
    assert!(on_disk.contains("status: fixed"), "{on_disk}");
}

/// The in-root-target case, decided in the issue: a link whose target is INSIDE the root is
/// refused too, and the target file is updated directly. The row for the link can only exist
/// from before the indexer's duplicate-skip (or after a link was re-pointed), and writing through
/// it would leave the TARGET's own catalog row behind its file (`row_behind_file`).
///
/// Reached the way reality reaches it: index a real file as `alias.md`, then replace it with a
/// link to `real.md`.
#[tokio::test]
async fn doc_update_refuses_a_stale_row_whose_link_now_points_inside_the_root_but_updates_the_target(
) {
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
    let alias_text = "---\nkind: spec\nstatus: draft\n---\n\nold alias\n";
    let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[
        ("real.md", VICTIM),
        ("alias.md", alias_text),
    ]);
    let (real, alias) = (root.join("real.md"), root.join("alias.md"));
    let (alias_id, real_id) = (id_at(&root, "alias.md"), id_at(&root, "real.md"));
    let row = |id: &str, path: &Path| {
        crate::librarian::catalog::artifact::TestArtifactRowBuilder::new(id)
            .with_abs_path(path.to_path_buf())
            .with_kind("spec")
            .build()
    };
    let ctx = derived_ctx(
        plain(&root),
        &[row(&alias_id, &alias), row(&real_id, &real)],
    );
    std::fs::remove_file(&alias).unwrap();
    std::os::unix::fs::symlink("real.md", &alias).unwrap();

    let err = update::call(&ctx, json!({"id": alias_id, "patch": {"status": "fixed"}}))
        .await
        .expect_err("a write through an in-root link is refused");
    assert!(format!("{err:#}").contains("a link or a file that is not UTF-8"));
    assert_eq!(std::fs::read_to_string(&real).unwrap(), VICTIM);

    // The target, addressed directly, is the supported route.
    update::call(&ctx, json!({"id": real_id, "patch": {"status": "fixed"}}))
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
    let (_outside, _tmp, root, ctx, victim, id) = derived_outward_link(VICTIM);
    let link = root.join("outward.md");

    let res = event_create::call(
        &ctx,
        json!({"artifact_id": id, "kind": "field_patch",
               "payload": {"field": "status", "to": "fixed"}}),
    )
    .await;

    let err = res.expect_err("the event must not succeed");
    assert!(
        format!("{err:#}").contains("a link or a file that is not UTF-8"),
        "{err:#}"
    );
    assert_victim_untouched(&victim, &link, VICTIM);
    let events: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row("SELECT count(*) FROM events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        events, 0,
        "no event may record a change that never happened"
    );
}

/// `doc(move)` resolves its document over the derived index, which holds no link: a catalogued
/// outward link is refused up front by its old row's id (and by key), nothing is renamed, and the
/// victim keeps its bytes. The refusal names why, and no path.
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

/// `doctor fix=repair_frontmatter_id` is the other caller of the same repair writer. Since
/// 2026-10-18 the sweep reads every row through the read door, so the file behind an outward link
/// is never read: its `id:` cannot be compared, the row is not a mismatch candidate, and nothing is
/// repaired or written (it used to be listed, and its repair refused as "symbolic link").
#[tokio::test]
async fn doctor_repair_frontmatter_id_does_not_rewrite_the_file_behind_a_catalogued_link() {
    let victim_text = "---\nid: 0123456789abcdef\nkind: spec\nstatus: draft\n---\n\nbody\n";
    let (_outside, root, ctx, victim, _id) = catalogued_outward_link(victim_text);
    let root_s = crate::util::fs::RepoPath::from_path(root.path()).into_string();

    let applied = doctor::call(
        &ctx,
        json!({"fix": "repair_frontmatter_id", "root": root_s, "confirm": true}),
    )
    .await
    .unwrap();

    assert_eq!(std::fs::read_to_string(&victim).unwrap(), victim_text);
    assert_eq!(applied["totals"]["files"], 0, "{applied}");
    assert_eq!(applied["repaired"], json!([]), "{applied}");
}

/// `doctor fix=export_augmentations` writes a sidecar and then stamps `expects_augmentation:`
/// into the ARTIFACT in place. For a link artifact that stamp would land in the outside file, so
/// the sweep must refuse BEFORE writing the sidecar (else a sidecar nothing declares is left).
#[tokio::test]
async fn doctor_export_augmentations_does_not_stamp_the_file_behind_a_catalogued_link() {
    let victim_text = "---\nkind: tracker\nstatus: draft\n---\n\nbody\n";
    let (_outside, root, ctx, victim, id) = catalogued_outward_link(victim_text);
    crate::librarian::catalog::augmentation::upsert(
        &ctx.catalog.lock(),
        &crate::librarian::catalog::augmentation::AugmentationRow {
            artifact_id: id.clone(),
            prompt: "p".into(),
            params: "{}".into(),
            last_refreshed_at: None,
            refresh_count: 0,
            created_at: "2026-08-01T00:00:00Z".into(),
            updated_at: "2026-08-01T00:00:00Z".into(),
            render_template: None,
            params_schema: None,
            append_mode: false,
            history_cap: None,
            entry_collection: None,
            refreshed_at_commit: None,
        },
    )
    .unwrap();
    let root_s = crate::util::fs::RepoPath::from_path(root.path()).into_string();

    let applied = doctor::call(
        &ctx,
        json!({"fix": "export_augmentations", "root": root_s, "confirm": true}),
    )
    .await
    .unwrap();

    assert_eq!(std::fs::read_to_string(&victim).unwrap(), victim_text);
    assert!(
        !root.path().join("docs/augmentations").exists(),
        "no sidecar may be written for an artifact the sweep cannot stamp: {applied}"
    );
    assert!(
        applied.to_string().contains("symbolic link"),
        "the refusal is reported, not swallowed: {applied}"
    );
}

/// `doc(link, rel="supersedes")` flips the DESTINATION's status in its file through the same
/// frontmatter writer. Reached the way an agent reaches it, so the call-site's ordering ("file
/// before catalog") is also checked: a refused write must leave no link row and no status change.
#[tokio::test]
async fn doc_link_supersedes_does_not_flip_the_status_of_a_file_behind_a_catalogued_link() {
    const NEWER: &str = "---\nkind: spec\nstatus: draft\ntitle: N\n---\n\nb\n";
    let (_outside, _tmp, root, ctx, victim, dst_id) =
        derived_outward_link_beside(VICTIM, &[("newer.md", NEWER)]);
    let src_id = crate::librarian::tools::testfixture::id_at(&root, "newer.md");

    let err = super::link::call(
        &ctx,
        json!({"src_id": src_id, "dst_id": dst_id, "rel": "supersedes"}),
    )
    .await
    .expect_err("superseding an artifact whose file is a link must be refused");

    assert!(
        format!("{err:#}").contains("a link or a file that is not UTF-8"),
        "{err:#}"
    );
    assert_victim_untouched(&victim, &root.join("outward.md"), VICTIM);
    assert_eq!(
        std::fs::read_to_string(root.join("newer.md")).unwrap(),
        NEWER,
        "the source got no line"
    );
    let row = artifact::get(&ctx.catalog.lock(), &dst_id)
        .unwrap()
        .unwrap();
    assert_ne!(row.status, "superseded", "the catalog must not record it");
    let links: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row("SELECT count(*) FROM artifact_link", [], |r| r.get(0))
        .unwrap();
    assert_eq!(links, 0, "no link row for a transition that never happened");
}
