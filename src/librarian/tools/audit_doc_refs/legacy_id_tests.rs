//! The hex lint on the derived path (E4d-R7): a 16-hex citation in a repository that has opted in to
//! the derived index is a form to migrate to `[[key]]`, never a gate, unless the old catalog is
//! non-empty and does not resolve it.
//!
//! Every test drives `call`, the entry the CLI and the MCP tool share, so what is asserted is the
//! answer a caller reads: the finding's `verdict`, `severity` and `notes`, and the `exit_code`.

use super::*;
use crate::librarian::catalog::artifact::{ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::testkit::opted_in;
use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
use crate::librarian::tools::TestToolContextBuilder;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

/// A committed document whose key is `plan` (the file stem).
const PLAN: &str = "---\nkind: spec\nstatus: active\ntitle: Plan A\n---\n# Plan A\n\nbody\n";

/// An id no catalog here holds.
const DEAD_ID: &str = "0123456789abcdef";

/// An opted-in checkout holding `docs/plan.md`.
fn checkout() -> (TempDir, PathBuf) {
    opted_in(&[("docs/plan.md", PLAN)])
}

/// The old catalog's row for the document `rel` of `root`: its id is the one the file's path gives.
fn row(root: &Path, rel: &str) -> ArtifactRow {
    TestArtifactRowBuilder::new(&id_at(root, rel))
        .with_abs_path(root.join(rel))
        .build()
}

/// An uncommitted file: the derived index lists it and the audit reads it from the working tree.
fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

async fn audit(ctx: &ToolContext, paths: &[&str], fail_on: &str) -> Value {
    call(
        ctx,
        serde_json::json!({ "paths": paths, "emit_tracker": false, "fail_on": fail_on }),
    )
    .await
    .unwrap()
}

/// The findings about a 16-hex citation, in the order the answer lists them.
fn id_findings(answer: &Value) -> Vec<&Value> {
    answer["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["ref_kind"] == "artifact_id")
        .collect()
}

/// A context on the old path: a plain directory (no opted-in repository), its catalog holding `rows`.
fn old_path_ctx(root: &Path, rows: &[ArtifactRow]) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for r in rows {
        crate::librarian::catalog::artifact::upsert(&cat, r).unwrap();
    }
    TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .build()
}

// mutation: the catalog-resolved branch returns `Resolved`, or leaves `notes` without the key.
#[tokio::test]
async fn a_hex_id_the_catalog_resolves_is_lint_with_the_grammar_form_on_the_derived_path() {
    let (_tmp, root) = checkout();
    let plan_id = id_at(&root, "docs/plan.md");
    write(&root, "docs/notes.md", &format!("See `{plan_id}`.\n"));
    let ctx = derived_ctx(plain(&root), &[row(&root, "docs/plan.md")]);

    let answer = audit(&ctx, &["docs/notes.md"], "high").await;
    let found = id_findings(&answer);

    assert_eq!(found.len(), 1, "{answer}");
    assert_eq!(found[0]["raw_ref"], plan_id.as_str(), "{answer}");
    assert_eq!(found[0]["verdict"], "legacy_id", "{answer}");
    assert_eq!(found[0]["severity"], "low", "{answer}");
    let notes = found[0]["notes"].as_str().unwrap_or_default();
    assert!(
        notes.contains("[[plan]]"),
        "the note teaches the document's own key: {notes}"
    );
    assert_eq!(answer["exit_code"], 0, "{answer}");
    assert_eq!(answer["n_refs_broken"], 0, "{answer}");
    assert_eq!(answer["n_refs_resolved"], 1, "{answer}");
}

// mutation: the empty-catalog branch returns `ArtifactMissing` (this is the CI case: no row, no
// gate) or `Resolved`; open the derived index for an id that needs no key.
#[tokio::test]
async fn a_hex_id_with_an_empty_catalog_is_lint_low_and_exits_0_at_fail_on_high() {
    let (_tmp, root) = checkout();
    write(&root, "docs/notes.md", &format!("See `{DEAD_ID}`.\n"));
    let ctx = derived_ctx(plain(&root), &[]);
    let index = crate::librarian::derived::schema::derived_catalog_in(&root);
    assert!(!index.exists(), "precondition: no derived index yet");

    let answer = audit(&ctx, &["docs/notes.md"], "high").await;
    let found = id_findings(&answer);

    assert_eq!(found.len(), 1, "{answer}");
    assert_eq!(found[0]["verdict"], "legacy_id", "{answer}");
    assert_eq!(found[0]["severity"], "low", "{answer}");
    assert_eq!(answer["exit_code"], 0, "{answer}");
    let notes = found[0]["notes"].as_str().unwrap_or_default();
    assert!(
        notes.contains("[[key]]"),
        "the plain remedy names the form: {notes}"
    );
    assert!(
        !index.exists(),
        "an id with no catalog row needs no key, so the derived index is not opened"
    );
}

// mutation: the non-empty-catalog miss is classified `LegacyId`.
#[tokio::test]
async fn a_dead_hex_id_keeps_artifact_missing_on_the_derived_path() {
    let (_tmp, root) = checkout();
    write(&root, "docs/notes.md", &format!("See `{DEAD_ID}`.\n"));
    let ctx = derived_ctx(plain(&root), &[row(&root, "docs/plan.md")]);

    let answer = audit(&ctx, &["docs/notes.md"], "high").await;
    let found = id_findings(&answer);

    assert_eq!(found.len(), 1, "{answer}");
    assert_eq!(found[0]["verdict"], "artifact_missing", "{answer}");
    assert_eq!(found[0]["severity"], "high", "{answer}");
    assert_eq!(answer["exit_code"], 1, "a dead id still gates: {answer}");
}

/// E4d Task 5 (t1m2): the self-citation carve-out holds on the derived path. A document the
/// non-empty catalog does not hold yet (a new file) that quotes its own id stays `Resolved`; without
/// the carve-out the id is one the catalog lacks, so `ArtifactMissing` at High would gate it.
// mutation: remove the own-id branch of `legacy_id_verdict`.
#[tokio::test]
async fn a_document_quoting_its_own_id_stays_resolved_on_the_derived_path() {
    let (_tmp, root) = checkout();
    let own = id_at(&root, "docs/new.md");
    write(&root, "docs/new.md", &format!("# New\n\nid: `{own}`\n"));
    let ctx = derived_ctx(plain(&root), &[row(&root, "docs/plan.md")]);

    let answer = audit(&ctx, &["docs/new.md"], "high").await;
    let found = id_findings(&answer);

    assert_eq!(found.len(), 1, "{answer}");
    assert_eq!(found[0]["raw_ref"], own.as_str(), "{answer}");
    assert_eq!(found[0]["verdict"], "resolved", "{answer}");
    assert_eq!(answer["exit_code"], 0, "{answer}");
    assert_eq!(answer["n_refs_broken"], 0, "{answer}");
}

// mutation: apply the three-way split on the old path too.
#[tokio::test]
async fn the_old_path_resolves_hex_ids_against_the_catalog_unchanged() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let live = id_at(root, "docs/plan.md");
    write(root, "docs/plan.md", PLAN);
    write(root, "docs/live.md", &format!("See `{live}`.\n"));
    write(root, "docs/dead.md", &format!("See `{DEAD_ID}`.\n"));

    // A populated catalog: the live id resolves, the dead one gates.
    let ctx = old_path_ctx(root, &[row(root, "docs/plan.md")]);
    let live_answer = audit(&ctx, &["docs/live.md"], "high").await;
    assert_eq!(id_findings(&live_answer)[0]["verdict"], "resolved");
    assert_eq!(live_answer["exit_code"], 0);
    let dead_answer = audit(&ctx, &["docs/dead.md"], "high").await;
    assert_eq!(id_findings(&dead_answer)[0]["verdict"], "artifact_missing");
    assert_eq!(id_findings(&dead_answer)[0]["severity"], "high");
    assert_eq!(dead_answer["exit_code"], 1);

    // An empty catalog disables the check: resolved, as before.
    let empty = old_path_ctx(root, &[]);
    let answer = audit(&empty, &["docs/dead.md"], "high").await;
    assert_eq!(id_findings(&answer)[0]["verdict"], "resolved", "{answer}");
    assert_eq!(answer["exit_code"], 0);
}

// mutation: leave `LegacyId` out of `is_resolved_verdict` and the `bucket` arm.
#[tokio::test]
async fn a_legacy_id_run_leaves_the_tracker_issue_count_unchanged() {
    let (_tmp, root) = checkout();
    let plan_id = id_at(&root, "docs/plan.md");
    write(
        &root,
        "docs/notes.md",
        &format!("See `{plan_id}` and `gone/missing.py`.\n"),
    );
    let ctx = derived_ctx(plain(&root), &[row(&root, "docs/plan.md")]);
    let args = serde_json::json!({ "paths": ["docs/notes.md"], "emit_tracker": true });

    let issues = |tracker: &str| {
        let tracker = tracker.to_owned();
        let ctx = &ctx;
        async move {
            let params = load_tracker_params(ctx, &tracker).await.unwrap().unwrap();
            params
                .issues
                .iter()
                .map(|i| i.raw_ref.clone())
                .collect::<Vec<_>>()
        }
    };

    let first = call(&ctx, args.clone()).await.unwrap();
    assert!(first.get("tracker_error").is_none(), "{first}");
    assert_eq!(
        id_findings(&first)[0]["verdict"],
        "legacy_id",
        "the id is reported: {first}"
    );
    let tracker = first["tracker_id"].as_str().unwrap().to_owned();
    assert_eq!(
        issues(&tracker).await,
        ["gone/missing.py"],
        "only the missing path opens an issue; the legacy id opens none"
    );

    let second = call(&ctx, args).await.unwrap();
    assert_eq!(second["tracker_id"], tracker.as_str(), "{second}");
    assert_eq!(issues(&tracker).await, ["gone/missing.py"]);
}

// mutation: drop the `tracker_error` key, or put it on a run whose write succeeded.
// A failed write is bug `dc9264faa2ac6fc7`'s neighbour, not the bug: the CLI still writes without an
// audit verb; this test pins only that the failure is no longer silent.
#[tokio::test]
async fn a_failed_tracker_write_reports_tracker_error() {
    let tmp = TempDir::new().unwrap();
    write(tmp.path(), "docs/spec.md", "See `foo.py`.\n");
    let ctx = old_path_ctx(tmp.path(), &[]);

    // The control: a write that lands carries no `tracker_error` key at all, so the answer of
    // every run that worked is the answer it was before.
    let ok = call(
        &ctx,
        serde_json::json!({ "paths": ["docs/spec.md"], "emit_tracker": true }),
    )
    .await
    .unwrap();
    assert!(ok["tracker_id"].is_string(), "{ok}");
    assert!(ok.get("tracker_error").is_none(), "{ok}");

    // A tracker id the catalog does not know: the read of its params is refused, so the write fails.
    let failed = call(
        &ctx,
        serde_json::json!({
            "paths": ["docs/spec.md"],
            "emit_tracker": true,
            "tracker_id": "ffffffffffffffff",
        }),
    )
    .await
    .unwrap();
    assert!(failed["tracker_id"].is_null(), "{failed}");
    let reason = failed["tracker_error"].as_str().unwrap_or_default();
    assert!(!reason.is_empty(), "the failure is named: {failed}");
    assert_eq!(
        failed["n_refs_found"], ok["n_refs_found"],
        "the scan's findings are still returned: {failed}"
    );
}

// mutation: drop `labelled_as_patch_id` from the inline arm of `parse_refs`; classify the control
// token as `ArtifactMissing` or `Resolved`.
#[tokio::test]
async fn a_patch_id_span_is_skipped_while_an_unlabelled_control_token_is_reported() {
    let (_tmp, root) = checkout();
    let control = "a1b2c3d4e5f60718";
    let patch = "92db5adf65b7a748";
    write(
        &root,
        "docs/notes.md",
        &format!("Fixed in `9f743091`, patch-id `{patch}`.\n\nSee also `{control}`.\n"),
    );
    let ctx = derived_ctx(plain(&root), &[]);

    let answer = audit(&ctx, &["docs/notes.md"], "high").await;
    let refs: Vec<(&str, &str)> = id_findings(&answer)
        .iter()
        .map(|f| {
            (
                f["raw_ref"].as_str().unwrap(),
                f["verdict"].as_str().unwrap(),
            )
        })
        .collect();

    assert_eq!(
        refs,
        [(control, "legacy_id")],
        "the labelled patch-id is no citation, the control is a legacy id: {answer}"
    );
}
/// Final review I1 (t4m13), the `audit_doc_refs` half: the note names a document's `[[key]]` only
/// where no other document holds that key, as `link_scan`'s `cite_as` does for the same input
/// (`derived_report_tests::link_scan_gives_no_cite_as_for_the_hex_id_of_a_document_whose_key_is_shared`).
/// A hex id of a document whose key is shared keeps the plain remedy; the control, the id of a
/// document whose key is its own, is told that key.
// mutation: drop the shared-key skip in `name_legacy_ids`.
#[tokio::test]
async fn a_hex_id_of_a_document_whose_key_is_shared_gets_no_key_advice() {
    let (_tmp, root) = opted_in(&[
        ("docs/plan.md", PLAN),
        ("docs/dup/same.md", PLAN),
        ("docs/other/same.md", PLAN),
    ]);
    let plan = id_at(&root, "docs/plan.md");
    let same = id_at(&root, "docs/dup/same.md");
    write(
        &root,
        "docs/notes.md",
        &format!("Shared `{same}`.\n\nUnique `{plan}`.\n"),
    );
    let ctx = derived_ctx(
        plain(&root),
        &[row(&root, "docs/plan.md"), row(&root, "docs/dup/same.md")],
    );

    let answer = audit(&ctx, &["docs/notes.md"], "high").await;
    let notes: Vec<(String, String, String)> = id_findings(&answer)
        .iter()
        .map(|f| {
            (
                f["raw_ref"].as_str().unwrap_or_default().to_owned(),
                f["verdict"].as_str().unwrap_or_default().to_owned(),
                f["notes"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();

    assert_eq!(
        notes,
        vec![
            (
                same.clone(),
                "legacy_id".to_owned(),
                super::resolver::LEGACY_ID_REMEDY.to_owned()
            ),
            (
                plan.clone(),
                "legacy_id".to_owned(),
                super::resolver::legacy_id_note("plan")
            ),
        ],
        "{answer}"
    );
}
