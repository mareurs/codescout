//! doctor's derived-path tests (E4d Tasks 2-3), moved out of `doctor.rs`'s `tests` module
//! unchanged.

use super::population::{holds, key_violations, nested_checkout, nested_in};
use super::tests::{seed_artifact, seed_session, TestProbe};
use super::*;
use crate::librarian::catalog::artifact::{upsert as art_upsert, TestArtifactRowBuilder};
use crate::librarian::catalog::Catalog;
use crate::librarian::tools::TestToolContextBuilder;

/// The derived-path twin of `summary_total_partitions_by_check` (E4d Task 2): on an opted-in
/// repository `total` still equals `sum(by_check)` with the two key checks in the sum, and a
/// collision's rows are part of `total` and `defects` (both key checks are defects).
// mutation: count the key rows in `violations` but not in `by_check`.
#[tokio::test]
async fn summary_total_partitions_by_check_on_an_opted_in_repository() {
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::tools::testfixture::{derived_ctx, plain};

    let (_tmp, root) = opted_in(&[
        ("docs/a/dup.md", KEY_DOC),
        ("docs/b/dup.md", KEY_DOC),
        ("docs/Bad_Name.md", KEY_DOC),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let report = call(&ctx, json!({})).await.unwrap();

    let summary = &report["summary"];
    let summed: u64 = summary["by_check"]
        .as_object()
        .unwrap()
        .values()
        .map(|v| v.as_u64().unwrap())
        .sum();
    assert_eq!(summary["total"].as_u64().unwrap(), summed, "{summary}");
    assert_eq!(summary["by_check"]["duplicate_key"], 2, "{summary}");
    assert_eq!(summary["by_check"]["invalid_key"], 1, "{summary}");
    let key_rows = rows_of(&report, "duplicate_key").len() + rows_of(&report, "invalid_key").len();
    assert_eq!(key_rows, 3);
    assert_eq!(
        summary["defects"].as_u64().unwrap(),
        summary["total"].as_u64().unwrap() - summary["informational"].as_u64().unwrap()
    );
    assert!(
        summary["defects"].as_u64().unwrap() >= 3,
        "the three key rows are defects: {summary}"
    );
}

/// A check that RAN and found nothing must appear in `by_check` with `0`,
/// never be absent.
///
/// `by_check` is built by iterating the violations that exist, so a check
/// contributes a key only if it fired. That makes absence carry three
/// different meanings at once — ran clean, never wired in, or held back by
/// its own threshold gate — and it resolves them in the one direction that
/// reads as a clean bill of health. The report is most reassuring exactly
/// when it is least informative.
///
/// The fixture seeds a row whose file EXISTS, so `missing_file` genuinely
/// executes and genuinely finds nothing; an empty catalog would leave the
/// per-artifact loop unentered and prove only that a check nobody ran is
/// absent, which is the thing already true today.
///
/// Mutation that must kill this: drop the zero-seeding of `by_check` and
/// the key disappears — the current behaviour.
#[tokio::test]
async fn by_check_names_a_clean_check_with_zero_rather_than_omitting_it() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("doc.md");
    std::fs::write(&file, "---\nkind: tracker\nstatus: active\n---\n# doc\n").unwrap();
    let path = crate::util::fs::RepoPath::from_path(&file).into_string();

    let cat = Catalog::open_in_memory().unwrap();
    seed_artifact(&cat, "1111111111111111", &path);
    let ctx = TestToolContextBuilder::new(cat).build();

    let report = call(&ctx, json!({})).await.unwrap();
    let by_check = report["summary"]["by_check"].as_object().unwrap();

    assert_eq!(
        by_check.get("missing_file").and_then(|v| v.as_u64()),
        Some(0),
        "a check that ran and found nothing must report 0, not be omitted — \
             absence is the only signal left for 'did not run'. by_check={by_check:?}"
    );
}
/// E4d Task 2, the old-path snapshot (R10, C1), written and run green BEFORE the key
/// checks existed: a repository that is not opted in keeps `summary.by_check`'s key set
/// and every serialized row byte for byte. The key set is the declared checks at that
/// commit, spelled out; the fixture's rows are fixed paths, so the bytes do not depend on
/// the machine.
#[tokio::test]
async fn an_old_path_doctor_report_keeps_its_by_check_key_set_and_row_bytes() {
    let cat = Catalog::open_in_memory().unwrap();
    seed_artifact(&cat, "aaaaaaaaaaaaaaaa", "/managed/root/gone.md");
    seed_artifact(&cat, "bbbbbbbbbbbbbbbb", "/elsewhere/repo/doc.md");
    let ctx = TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "managed".to_string(),
            path: PathBuf::from("/managed/root"),
        })
        .build();
    assert!(
        crate::librarian::tools::derived_checkout(&ctx)
            .unwrap()
            .is_none(),
        "precondition: the old path"
    );

    let report = call(&ctx, json!({})).await.unwrap();

    let keys: Vec<&str> = report["summary"]["by_check"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "abs_path_must_be_absolute",
            "abs_path_outside_managed_roots",
            "ads_colon_in_abs_path",
            "archived_fix_sha_unresolvable",
            "augmentation_declaration_unparseable",
            "augmentation_declared_but_absent",
            "backslash_in_abs_path",
            "backslash_in_git_root",
            "cited_prefix_with_no_definer",
            "claim_held_by_dead_session",
            "claim_held_by_live_session",
            "claim_unresolvable_here",
            "claim_without_claimant",
            "declared_root_missing",
            "dotdot_segment_in_abs_path",
            "entry_cited_from_outside_but_undeclared",
            "entry_conditional_past_due",
            "entry_dated_stale",
            "entry_defined_twice",
            "entry_prefix_declared_twice",
            "entry_without_definition",
            "fix_anchor_missing_patch_id",
            "frontmatter_id_is_not_a_catalog_id",
            "frontmatter_id_mismatch",
            "frontmatter_status_mismatch",
            "ledger_defines_nothing",
            "missing_file",
            "non_terminal_status_with_fix_anchor",
            "open_bug_cited_from_source",
            "open_bug_under_live_edit",
            "params_behind_body",
            "params_status_drift",
            "premature_archive_citation",
            "rendered_region_drift",
            "retired_object_still_present",
            "retired_vector_collection_present",
            "row_behind_file",
            "sidecar_shape_drift",
            "sidecar_unparseable",
            "snapshot_drift",
            "terminal_status_with_caveat",
            "terminal_status_without_fix_anchor",
            "unregistered_worktree_dir",
            "unterminated_fence",
            "validity_unparseable",
        ],
        "the old path's by_check key set is the declared checks"
    );
    assert_eq!(
        serde_json::to_string(&report["violations"]).unwrap(),
        concat!(
            r#"[{"check":"missing_file","artifact_id":"bbbbbbbbbbbbbbbb","path":"/elsewhere/repo/doc.md","detail":"file does not exist on disk"},"#,
            r#"{"check":"abs_path_outside_managed_roots","artifact_id":"bbbbbbbbbbbbbbbb","path":"/elsewhere/repo/doc.md","detail":"resolves under none of the 1 managed root(s), so doc(move) and doc(delete) will refuse this row. Expected if it belongs to another workspace; a defect if it should be under one of: /managed/root"},"#,
            r#"{"check":"missing_file","artifact_id":"aaaaaaaaaaaaaaaa","path":"/managed/root/gone.md","detail":"file does not exist on disk"}]"#,
        ),
        "the old path's serialized rows are byte-identical (no `key` field)"
    );
}
/// A document with frontmatter and a fence that is never closed.
const UNCLOSED_FENCE_DOC: &str =
    "---\nkind: spec\nstatus: active\ntitle: T\n---\n# T\n\n```rust\nnever closed\n";

/// A document with the frontmatter the derived index reads, for the key-check fixtures.
const KEY_DOC: &str = "---\nkind: spec\nstatus: active\ntitle: T\n---\n# T\n";

/// The doctor report of `ctx`, with the rows of `check` (the whole `violations` list is
/// not capped for these two checks).
fn rows_of<'a>(report: &'a Value, check: &str) -> Vec<&'a Value> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["check"] == check)
        .collect()
}

/// A context over the project at `root`: derived reads on (the production context), the old
/// catalog empty, the checkout as the one catalog root.
fn project_ctx(root: &std::path::Path) -> ToolContext {
    TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(std::sync::Arc::new(
            crate::librarian::tools::testfixture::plain(root),
        ))
        .with_derived_reads()
        .build()
}

/// E4d Task 2: a real key collision in an opted-in checkout is a `duplicate_key` row for
/// each holder. Each row names its holder by `rel_path` and by the shared key, keeps the old
/// id because the key cannot address one of two documents (E4c2-R3 (b)), and its detail names
/// every holder by `rel_path`, never by an absolute path.
// mutation: report the collision once, for the first holder; name an absolute path.
#[tokio::test]
async fn doctor_reports_a_duplicate_key_from_the_derived_index() {
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};

    let (_tmp, root) = opted_in(&[
        ("docs/a/dup.md", KEY_DOC),
        ("docs/b/dup.md", KEY_DOC),
        ("docs/fine.md", KEY_DOC),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let report = call(&ctx, json!({})).await.unwrap();

    let rows = rows_of(&report, "duplicate_key");
    assert_eq!(rows.len(), 2, "one row per holder: {rows:?}");
    for (row, rel) in rows.iter().zip(["docs/a/dup.md", "docs/b/dup.md"]) {
        assert_eq!(row["path"], rel, "{row}");
        assert_eq!(row["key"], "dup", "{row}");
        assert_eq!(row["artifact_id"], id_at(&root, rel), "{row}");
        let detail = row["detail"].as_str().unwrap();
        assert!(
            detail.contains("docs/a/dup.md") && detail.contains("docs/b/dup.md"),
            "the detail names every holder by rel_path: {detail}"
        );
        assert!(
            !detail.contains(root.to_str().unwrap()),
            "no absolute path: {detail}"
        );
    }
    assert_eq!(report["summary"]["by_check"]["duplicate_key"], 2);
    assert_eq!(report["summary"]["by_check"]["invalid_key"], 0);
    assert_eq!(
        rows_of(&report, "invalid_key").len(),
        0,
        "a collision is not an invalid name"
    );
}

/// E4d Task 2: a file name that gives no key is an `invalid_key` row: a hex-shaped name and a
/// non-canonical one. The document has no key to address it, so the row keeps the old id and
/// its `key` is null; the detail says what the name gave.
// mutation: skip the `invalid_key` problem rows; give the row the key the name gave.
#[tokio::test]
async fn doctor_reports_a_hex_shaped_file_name_as_invalid_key() {
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};

    let (_tmp, root) = opted_in(&[
        ("docs/0123456789abcdef.md", KEY_DOC),
        ("docs/Bad_Name.md", KEY_DOC),
        ("docs/fine.md", KEY_DOC),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let report = call(&ctx, json!({})).await.unwrap();

    let rows = rows_of(&report, "invalid_key");
    assert_eq!(rows.len(), 2, "{rows:?}");
    let by_path: std::collections::BTreeMap<&str, &Value> = rows
        .iter()
        .map(|row| (row["path"].as_str().unwrap(), *row))
        .collect();
    let hex = by_path["docs/0123456789abcdef.md"];
    assert!(hex["detail"].as_str().unwrap().contains("0123456789abcdef"));
    assert!(
        hex["detail"].as_str().unwrap().contains("16 hex"),
        "{}",
        hex["detail"]
    );
    let bad = by_path["docs/Bad_Name.md"];
    assert!(bad["detail"].as_str().unwrap().contains("bad_name"));
    for (rel, row) in &by_path {
        assert_eq!(row["artifact_id"], id_at(&root, rel), "{row}");
        assert!(
            row.as_object().unwrap().get("key").is_none(),
            "a name that gives no key has none to show: {row}"
        );
        assert!(
            !row["detail"]
                .as_str()
                .unwrap()
                .contains(root.to_str().unwrap()),
            "no absolute path: {row}"
        );
    }
    assert_eq!(report["summary"]["by_check"]["invalid_key"], 2);
    assert_eq!(report["summary"]["by_check"]["duplicate_key"], 0);
}

/// E4d Task 2, R10: the key checks are defects of the derived path, absent on the old one. The
/// same collision and bad name in a repository that has not opted in give no row and no
/// `by_check` key.
// mutation: seed `by_check` from `Check::ALL` whatever the path.
#[tokio::test]
async fn doctor_key_checks_are_absent_from_rows_and_by_check_on_the_old_path() {
    use crate::librarian::derived::testkit::committed_checkout;

    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    committed_checkout(
        &root,
        &[
            ("docs/a/dup.md", KEY_DOC),
            ("docs/b/dup.md", KEY_DOC),
            ("docs/0123456789abcdef.md", KEY_DOC),
            ("docs/fence.md", UNCLOSED_FENCE_DOC),
        ],
    );
    let ctx = project_ctx(&root);
    // The old catalog holds the row of the file with the unterminated fence.
    art_upsert(
        &ctx.catalog.lock(),
        &crate::librarian::tools::find_derived::find_derived_tests::old_row(
            &root,
            "docs/fence.md",
            "OLD",
        ),
    )
    .unwrap();
    assert!(
        crate::librarian::tools::derived_checkout(&ctx)
            .unwrap()
            .is_none(),
        "precondition: a repository that has not opted in"
    );

    let report = call(&ctx, json!({})).await.unwrap();

    for check in ["duplicate_key", "invalid_key"] {
        assert!(rows_of(&report, check).is_empty(), "{check}");
        assert!(
            report["summary"]["by_check"].get(check).is_none(),
            "{check} must not be a by_check key on the old path"
        );
    }
    assert_eq!(
        report["summary"]["by_check"].as_object().unwrap().len(),
        Check::ALL.len() - 2 - ROW_UPKEEP_CHECKS.len(),
        "Check::ALL without the two derived-path checks and without the row-upkeep checks, which do \
         not run on a checkout that has not opted in (E7e-1)"
    );
    // E7e-1: the old row of `docs/fence.md` is read by no check, so no finding comes from it.
    assert_eq!(report["summary"]["total"], 0, "{}", report["violations"]);
    assert!(rows_of(&report, "unterminated_fence").is_empty());
}

/// E4d Task 2, R10: on an opted-in run the key checks are `by_check` keys, `0` meaning they
/// ran and found nothing. Writes are on and the checkout is in no umbrella, so its old-catalog
/// rows are no longer kept: the eleven catalog-row checks are `not_run` there (E6b-R20) and
/// every other check is a key.
// mutation: leave the key checks out of `by_check` when nothing fires.
#[tokio::test]
async fn doctor_by_check_carries_the_key_checks_with_zero_on_a_clean_opted_in_repository() {
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::tools::testfixture::{derived_ctx, plain};

    let (_tmp, root) = opted_in(&[("docs/plan.md", KEY_DOC)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let report = call(&ctx, json!({})).await.unwrap();

    let by_check = report["summary"]["by_check"].as_object().unwrap();
    assert_eq!(
        by_check.get("duplicate_key"),
        Some(&json!(0)),
        "{by_check:?}"
    );
    assert_eq!(by_check.get("invalid_key"), Some(&json!(0)), "{by_check:?}");
    assert_eq!(
        by_check.len(),
        Check::ALL.len() - ROW_UPKEEP_CHECKS.len(),
        "{by_check:?}"
    );
}

/// E4d Task 2, R3: `key` is skipped when absent, so every old-path and catalog-only row is
/// byte-identical, and a row an older writer made (no `key`) still deserializes.
// mutation: drop `skip_serializing_if` from `Violation.key`.
#[test]
fn an_old_path_violation_serializes_without_a_key_field() {
    let old = Violation::new("missing_file", Some("a".into()), "/x/y.md", "d");
    assert_eq!(
        serde_json::to_string(&old).unwrap(),
        r#"{"check":"missing_file","artifact_id":"a","path":"/x/y.md","detail":"d"}"#
    );
    let back: Violation = serde_json::from_str(
        r#"{"check":"missing_file","artifact_id":"a","path":"/x/y.md","detail":"d"}"#,
    )
    .unwrap();
    assert_eq!(back, old);
    assert_eq!(back.key, None);

    let keyed = Violation::derived(
        "duplicate_key",
        &DocNames::new("docs/a.md".into(), Some("a".into())).shared(2),
        "0123456789abcdef",
        "d",
    );
    let text = serde_json::to_string(&keyed).unwrap();
    assert_eq!(
        text,
        r#"{"check":"duplicate_key","artifact_id":"0123456789abcdef","path":"docs/a.md","detail":"d","key":"a"}"#
    );
    assert_eq!(serde_json::from_str::<Violation>(&text).unwrap(), keyed);
}

/// E4d Task 2, R3: the adapter gives `path` = `rel_path` and `key` always, and the old id
/// exactly where `DocNames::needs_id` says the key cannot address the document.
// mutation: always keep the id; never keep it; put the old id in `path`.
#[test]
fn the_derived_violation_adapter_keeps_the_id_only_where_the_key_cannot_address() {
    let hex = "0123456789abcdef";
    let one = Violation::derived(
        "missing_file",
        &DocNames::new("docs/a.md".into(), Some("a".into())).shared(1),
        hex,
        "d",
    );
    assert_eq!(
        (
            one.artifact_id.as_deref(),
            one.path.as_str(),
            one.key.as_deref()
        ),
        (None, "docs/a.md", Some("a"))
    );
    let shared = Violation::derived(
        "missing_file",
        &DocNames::new("docs/a.md".into(), Some("a".into())).shared(2),
        hex,
        "d",
    );
    assert_eq!(shared.artifact_id.as_deref(), Some(hex));
    let keyless = Violation::derived(
        "missing_file",
        &DocNames::new("docs/A_B.md".into(), None),
        hex,
        "d",
    );
    assert_eq!(
        (keyless.artifact_id.as_deref(), keyless.key.as_deref()),
        (Some(hex), None)
    );
    let foreign = Violation::derived(
        "missing_file",
        &DocNames::new("docs/a.md".into(), Some("a".into())).foreign(true),
        hex,
        "d",
    );
    assert_eq!(foreign.artifact_id.as_deref(), Some(hex));
}

/// E4d Task 2: a linked-worktree session names a document by the old id the worktree's own
/// row gives it (`old_ids`), read before the catalog lock the report holds.
// mutation: derive the id from `artifact_id_from_abs(<main>/<rel>)` for a worktree session.
#[tokio::test]
async fn doctor_key_rows_in_a_worktree_session_carry_the_worktrees_old_id() {
    use crate::librarian::derived::testkit::linked_worktree;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at};

    let (_tmp, main, wt, project) =
        linked_worktree(&[("docs/a/dup.md", KEY_DOC), ("docs/b/dup.md", KEY_DOC)]);
    let row = TestArtifactRowBuilder::new("00000000000000a1")
        .with_abs_path(wt.join("docs/a/dup.md"))
        .build();
    let ctx = derived_ctx(project, &[row]);

    let report = call(&ctx, json!({})).await.unwrap();

    // `scope=project` covers the main checkout too (E4d-R4, Task 3c): its own two rows name it.
    let all = rows_of(&report, "duplicate_key");
    let (rows, main_rows): (Vec<&Value>, Vec<&Value>) =
        all.iter().partition(|r| r.get("checkout").is_none());
    assert_eq!(main_rows.len(), 2, "{all:?}");
    assert!(
        main_rows.iter().all(|r| r["checkout"] == "checkout"),
        "{main_rows:?}"
    );
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0]["path"], "docs/a/dup.md");
    assert_eq!(
        rows[0]["artifact_id"], "00000000000000a1",
        "the worktree's own row wins"
    );
    assert_eq!(rows[1]["path"], "docs/b/dup.md");
    assert_eq!(
        rows[1]["artifact_id"],
        id_at(&main, "docs/b/dup.md"),
        "no row: the id of <main>/<rel_path>"
    );
}

// ---- E4d Task 3: the file-grain fixture and the old-path snapshot ------------------------

/// The rows of the file-grain fixture: (id, rel_path, kind, status). Fixed ids, so the
/// old path's rows do not depend on the machine.
const FG_ROWS: &[(&str, &str, &str, &str)] = &[
    (
        "f000000000000001",
        "docs/trackers/log.md",
        "tracker",
        "active",
    ),
    ("f000000000000002", "docs/notes/cite-1.md", "spec", "active"),
    ("f000000000000003", "docs/notes/cite-2.md", "spec", "active"),
    ("f000000000000004", "docs/notes/cite-3.md", "spec", "active"),
    ("f000000000000005", "docs/notes/cite-4.md", "spec", "active"),
    ("f000000000000006", "docs/notes/cite-5.md", "spec", "active"),
    (
        "f000000000000007",
        "docs/trackers/q1.md",
        "tracker",
        "active",
    ),
    (
        "f000000000000008",
        "docs/trackers/q2.md",
        "tracker",
        "active",
    ),
    ("f000000000000009", "docs/notes/zz.md", "spec", "active"),
    (
        "f00000000000000a",
        "docs/issues/2026-01-01-caveat.md",
        "bug",
        "fixed",
    ),
    (
        "f00000000000000b",
        "docs/issues/2026-01-02-sha-only.md",
        "bug",
        "fixed",
    ),
    (
        "f00000000000000c",
        "docs/issues/2026-01-03-open-anchored.md",
        "bug",
        "open",
    ),
    (
        "f00000000000000d",
        "docs/issues/2026-01-04-taken.md",
        "bug",
        "taken",
    ),
    (
        "f00000000000000e",
        "docs/issues/archive/2026-01-05-archived.md",
        "bug",
        "fixed",
    ),
    ("f00000000000000f", "docs/notes/fence.md", "spec", "active"),
    (
        "f000000000000010",
        "docs/notes/premature.md",
        "spec",
        "active",
    ),
];

/// A document of the fixture: frontmatter (`kind`, `status`, `title`, plus `extra` lines)
/// and a body.
fn fg_doc(kind: &str, status: &str, title: &str, extra: &str, body: &str) -> String {
    format!("---\nkind: {kind}\nstatus: {status}\ntitle: {title}\n{extra}---\n# {title}\n\n{body}")
}

/// The files of the file-grain fixture (E4d Task 3), whose contents make the file-grain checks
/// fire; `opt_in` adds the committed ignore line of the derived catalog.
fn fg_files(opt_in: bool) -> Vec<(String, String)> {
    use crate::librarian::derived::guard::IGNORE_LINE;

    let ledger = fg_doc(
        "tracker",
        "active",
        "Log",
        "entry_prefix: LG\n",
        "## LG-1 — conditional entry\n\n**Valid:** conditional — the release ships\n\n\
             ## LG-2 — dated entry\n\n**Valid:** dated 2020-01-01\n\n\
             ## LG-3 — undeclared entry\n\nBody.\n\n\
             ## LG-4 — bad validity\n\n**Valid:** sometimes\n\n\
             ## LG-5 — first\n\nOne.\n\n## LG-5 — second\n\nTwo.\n",
    );
    let mut files: Vec<(String, String)> = vec![("docs/trackers/log.md".into(), ledger)];
    for n in 1..=5 {
        files.push((
            format!("docs/notes/cite-{n}.md"),
            fg_doc(
                "spec",
                "active",
                &format!("Cite {n}"),
                "",
                "See LG-1, LG-2, LG-3 and LG-4.\n",
            ),
        ));
    }
    files.extend([
        (
            "docs/trackers/q1.md".to_string(),
            fg_doc(
                "tracker",
                "active",
                "Q1",
                "entry_prefix: QQ\n",
                "## QQ-1 — a\n",
            ),
        ),
        (
            "docs/trackers/q2.md".to_string(),
            fg_doc(
                "tracker",
                "active",
                "Q2",
                "entry_prefix: QQ\n",
                "Nothing yet.\n",
            ),
        ),
        (
            "docs/notes/zz.md".to_string(),
            fg_doc("spec", "active", "ZZ", "", "See ZZ-7 and ZZ-8.\n"),
        ),
        (
            "docs/issues/2026-01-01-caveat.md".to_string(),
            fg_doc(
                "bug",
                "fixed",
                "Caveat",
                "unverified: \"not reproduced on CI\"\n",
                "Body.\n",
            ),
        ),
        (
            "docs/issues/2026-01-02-sha-only.md".to_string(),
            fg_doc(
                "bug",
                "fixed",
                "Sha only",
                "",
                "## Fix provenance\n\n- **SHA:** `1234567`\n",
            ),
        ),
        (
            "docs/issues/2026-01-03-open-anchored.md".to_string(),
            fg_doc(
                "bug",
                "open",
                "Open anchored",
                "",
                "## Fix provenance\n\n- **SHA:** `1234567`\n\
                     - **patch-id:** `abcdef0123456789abcdef0123456789abcdef01`\n",
            ),
        ),
        (
            "docs/issues/2026-01-04-taken.md".to_string(),
            fg_doc("bug", "taken", "Taken", "", "Body.\n"),
        ),
        (
            "docs/issues/archive/2026-01-05-archived.md".to_string(),
            fg_doc(
                "bug",
                "fixed",
                "Archived",
                "",
                "## Fix provenance\n\n\
                     - **SHA:** `0123456789abcdef0123456789abcdef01234567`\n\
                     - **patch-id:** `abcdef0123456789abcdef0123456789abcdef01`\n",
            ),
        ),
        (
            "docs/notes/fence.md".to_string(),
            fg_doc("spec", "active", "Fence", "", "```\nnever closed\n"),
        ),
        (
            "docs/notes/premature.md".to_string(),
            fg_doc(
                "spec",
                "active",
                "Premature",
                "",
                "See docs/issues/archive/2026-01-03-open-anchored.md for the fix.\n",
            ),
        ),
        (
            "src/lib.rs".to_string(),
            "// docs/issues/2026-01-03-open-anchored.md\npub fn f() {}\n".to_string(),
        ),
    ]);
    if opt_in {
        files.push((".gitignore".into(), format!("{IGNORE_LINE}\n")));
    }
    files
}

/// The old catalog's rows of `spec` (id, rel_path, kind, status) under `root`.
fn fg_rows(
    root: &std::path::Path,
    spec: &[(&str, &str, &str, &str)],
) -> Vec<crate::librarian::catalog::artifact::ArtifactRow> {
    spec.iter()
        .map(|(id, rel, kind, status)| {
            TestArtifactRowBuilder::new(id)
                .with_abs_path(root.join(rel))
                .with_kind(kind)
                .with_status(status)
                .build()
        })
        .collect()
}

/// The file-grain fixture (E4d Task 3): one committed checkout whose files make the
/// file-grain checks fire, and the old catalog's rows for its documents. `opt_in` commits
/// the catalog's ignore line, so the repository reads its derived index; without it the
/// repository has not opted in and doctor takes the old path. The root is
/// `<canonical temp dir>/fg-repo`.
fn file_grain_fixture(
    opt_in: bool,
) -> (
    tempfile::TempDir,
    PathBuf,
    Vec<crate::librarian::catalog::artifact::ArtifactRow>,
) {
    file_grain_fixture_with(opt_in, &[], &[])
}

/// [`file_grain_fixture`] with `extra_files` committed beside its files and `extra_rows` (id,
/// rel_path, kind, status) added to its old catalog. A file with no row is a document the old
/// catalog does not hold; a row with no file is one whose file is missing.
fn file_grain_fixture_with(
    opt_in: bool,
    extra_files: &[(&str, &str)],
    extra_rows: &[(&str, &str, &str, &str)],
) -> (
    tempfile::TempDir,
    PathBuf,
    Vec<crate::librarian::catalog::artifact::ArtifactRow>,
) {
    let extra: Vec<(String, String)> = extra_files
        .iter()
        .map(|(rel, text)| (rel.to_string(), text.to_string()))
        .collect();
    file_grain_fixture_at(opt_in, |_| extra, extra_rows)
}

/// [`file_grain_fixture_with`] whose extra files are written knowing the root (a file that
/// names another document by its old id, which the root decides).
fn file_grain_fixture_at(
    opt_in: bool,
    extra_files: impl FnOnce(&std::path::Path) -> Vec<(String, String)>,
    extra_rows: &[(&str, &str, &str, &str)],
) -> (
    tempfile::TempDir,
    PathBuf,
    Vec<crate::librarian::catalog::artifact::ArtifactRow>,
) {
    use crate::librarian::derived::testkit::committed_checkout;

    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("fg-repo");
    let mut files = fg_files(opt_in);
    files.extend(extra_files(&root));
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(rel, text)| (rel.as_str(), text.as_str()))
        .collect();
    committed_checkout(&root, &refs);
    let mut rows = fg_rows(&root, FG_ROWS);
    rows.extend(fg_rows(&root, extra_rows));
    (tmp, root, rows)
}

/// The context of a session in the fixture's checkout at `root`, its old catalog holding
/// `rows`, built as the MCP server builds it (`with_derived_reads`): whether the derived
/// index is read is the repository's own opt-in.
fn file_grain_ctx(
    root: &std::path::Path,
    rows: &[crate::librarian::catalog::artifact::ArtifactRow],
) -> ToolContext {
    file_grain_ctx_with(root, rows, false)
}

/// [`file_grain_ctx`] for a checkout that keeps its old-catalog rows (E6b-R18): the checkout
/// sits in an umbrella whose other member has no git repository (`rows_kept_umbrella`), so
/// doctor runs its catalog-row checks there (R20).
fn file_grain_ctx_rows_kept(
    root: &std::path::Path,
    rows: &[crate::librarian::catalog::artifact::ArtifactRow],
) -> ToolContext {
    file_grain_ctx_with(root, rows, true)
}

/// [`file_grain_ctx`], in an umbrella that keeps its rows when `rows_kept`.
fn file_grain_ctx_with(
    root: &std::path::Path,
    rows: &[crate::librarian::catalog::artifact::ArtifactRow],
    rows_kept: bool,
) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for row in rows {
        art_upsert(&cat, row).unwrap();
    }
    let builder = TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(std::sync::Arc::new(
            crate::librarian::tools::testfixture::plain(root),
        ))
        .with_derived_reads();
    if rows_kept {
        builder
            .with_umbrellas(crate::librarian::tools::testfixture::rows_kept_umbrella(
                root,
            ))
            .build()
    } else {
        builder.build()
    }
}

/// [`file_grain_ctx`] over `DerivedSource::Absent`: the old doctor arm, which no production
/// context reaches (a checkout that has not opted in is reported as `not_opted_in`, E7e-1). For
/// the tests whose subject is that arm; E7e-5 deletes it and them together.
fn file_grain_ctx_absent(
    root: &std::path::Path,
    rows: &[crate::librarian::catalog::artifact::ArtifactRow],
) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for row in rows {
        art_upsert(&cat, row).unwrap();
    }
    TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(std::sync::Arc::new(
            crate::librarian::tools::testfixture::plain(root),
        ))
        .build()
}

/// `text` with every occurrence of the fixture's root written `$ROOT`, so a snapshot does not
/// depend on the temp directory.
fn rooted(text: &str, root: &std::path::Path) -> String {
    text.replace(&*root.to_string_lossy(), "$ROOT")
}

/// E4d Task 3, the old-path snapshot (C1), written and run green BEFORE Task 3's code: a
/// repository that has not opted in keeps `violations`, `summary.by_check` and
/// `summary.total` byte for byte, over a fixture whose files make 14 of the 20 file-grain
/// checks fire. Only those named fields are compared (`catalog_health` holds maps that depend
/// on the machine). The temp root is written `$ROOT` and the age of a `dated` entry
/// `<N>d old` (it moves with the clock); every other byte of the serialized rows is pinned by
/// its SHA-256, and each row's check, id and path are spelled out so a failure says which
/// row moved.
///
/// Re-pinned when the doctor remedies stopped citing `tracker-conventions` sections: a row whose
/// remedy cited one carries the new remedy text. The doctor code changed in those strings only.
///
/// E7e-1: the subject is the old arm (a context that does not read derived, `DerivedSource::Absent`);
/// a checkout that has not opted in no longer reaches it (see
/// `doctor_on_a_checkout_that_has_not_opted_in_reports_the_line_to_commit_and_runs_no_row_check`).
#[tokio::test]
async fn the_old_doctor_report_is_byte_identical_when_not_opted_in() {
    use sha2::{Digest, Sha256};

    let (_tmp, root, rows) = file_grain_fixture(false);
    let ctx = file_grain_ctx_absent(&root, &rows);
    assert!(
        crate::librarian::tools::derived_checkout(&ctx)
            .unwrap()
            .is_none(),
        "precondition: the repository has not opted in"
    );

    let report = call(&ctx, json!({})).await.unwrap();

    assert_eq!(report["summary"]["total"], 17);
    assert_eq!(
        serde_json::to_string(&report["summary"]["by_check"]).unwrap(),
        concat!(
            r#"{"abs_path_must_be_absolute":0,"abs_path_outside_managed_roots":0,"#,
            r#""ads_colon_in_abs_path":0,"#,
            r#""archived_fix_sha_unresolvable":3,"augmentation_declaration_unparseable":0,"#,
            r#""augmentation_declared_but_absent":0,"backslash_in_abs_path":0,"#,
            r#""backslash_in_git_root":0,"cited_prefix_with_no_definer":0,"#,
            r#""claim_held_by_dead_session":0,"claim_held_by_live_session":0,"#,
            r#""claim_unresolvable_here":0,"claim_without_claimant":1,"#,
            r#""declared_root_missing":0,"dotdot_segment_in_abs_path":0,"#,
            r#""entry_cited_from_outside_but_undeclared":1,"entry_conditional_past_due":1,"#,
            r#""entry_dated_stale":1,"entry_defined_twice":1,"#,
            r#""entry_prefix_declared_twice":2,"entry_without_definition":0,"#,
            r#""fix_anchor_missing_patch_id":1,"frontmatter_id_is_not_a_catalog_id":0,"#,
            r#""frontmatter_id_mismatch":0,"frontmatter_status_mismatch":0,"#,
            r#""ledger_defines_nothing":0,"missing_file":0,"#,
            r#""non_terminal_status_with_fix_anchor":1,"open_bug_cited_from_source":0,"#,
            r#""open_bug_under_live_edit":0,"params_behind_body":0,"params_status_drift":0,"#,
            r#""premature_archive_citation":1,"rendered_region_drift":0,"#,
            r#""retired_object_still_present":0,"retired_vector_collection_present":0,"#,
            r#""row_behind_file":0,"sidecar_shape_drift":0,"sidecar_unparseable":0,"#,
            r#""snapshot_drift":0,"terminal_status_with_caveat":1,"#,
            r#""terminal_status_without_fix_anchor":1,"unregistered_worktree_dir":0,"#,
            r#""unterminated_fence":1,"validity_unparseable":1}"#,
        ),
        "the old path's by_check, keys and counts"
    );
    let shape: Vec<(String, String, String)> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["check"].as_str().unwrap().to_string(),
                v["artifact_id"].as_str().unwrap_or("null").to_string(),
                rooted(v["path"].as_str().unwrap(), &root),
            )
        })
        .collect();
    let expected: Vec<(String, String, String)> = [
        (
            "entry_defined_twice",
            "f000000000000001",
            "docs/trackers/log.md",
        ),
        (
            "entry_prefix_declared_twice",
            "f000000000000007",
            "docs/trackers/q1.md",
        ),
        (
            "entry_prefix_declared_twice",
            "f000000000000008",
            "docs/trackers/q2.md",
        ),
        (
            "premature_archive_citation",
            "null",
            "docs/notes/premature.md",
        ),
        (
            "terminal_status_with_caveat",
            "f00000000000000a",
            "docs/issues/2026-01-01-caveat.md",
        ),
        (
            "entry_conditional_past_due",
            "f000000000000001",
            "docs/trackers/log.md",
        ),
        (
            "entry_dated_stale",
            "f000000000000001",
            "docs/trackers/log.md",
        ),
        (
            "entry_cited_from_outside_but_undeclared",
            "f000000000000001",
            "docs/trackers/log.md",
        ),
        (
            "validity_unparseable",
            "f000000000000001",
            "docs/trackers/log.md",
        ),
        (
            "archived_fix_sha_unresolvable",
            "f00000000000000b",
            "docs/issues/2026-01-02-sha-only.md",
        ),
        (
            "archived_fix_sha_unresolvable",
            "f00000000000000c",
            "docs/issues/2026-01-03-open-anchored.md",
        ),
        (
            "archived_fix_sha_unresolvable",
            "f00000000000000e",
            "docs/issues/archive/2026-01-05-archived.md",
        ),
        (
            "terminal_status_without_fix_anchor",
            "f00000000000000a",
            "docs/issues/2026-01-01-caveat.md",
        ),
        (
            "fix_anchor_missing_patch_id",
            "f00000000000000b",
            "docs/issues/2026-01-02-sha-only.md",
        ),
        (
            "non_terminal_status_with_fix_anchor",
            "f00000000000000c",
            "docs/issues/2026-01-03-open-anchored.md",
        ),
        (
            "unterminated_fence",
            "f00000000000000f",
            "docs/notes/fence.md",
        ),
        (
            "claim_without_claimant",
            "f00000000000000d",
            "docs/issues/2026-01-04-taken.md",
        ),
    ]
    .iter()
    .map(|(c, i, p)| (c.to_string(), i.to_string(), format!("$ROOT/{p}")))
    .collect();
    assert_eq!(shape, expected, "each row's check, id and path, in order");
    let days = regex::Regex::new(r"\b\d+d old\b").unwrap();
    let normalized = days
        .replace_all(
            &rooted(
                &serde_json::to_string(&report["violations"]).unwrap(),
                &root,
            ),
            "<N>d old",
        )
        .into_owned();
    let digest = format!("{:x}", Sha256::digest(normalized.as_bytes()));
    assert_eq!(
        digest, "0127b2b72868e80f2349409006c1b0303305e9f1f8a0c7d695ca47d3caff80ed",
        "the old path's serialized rows changed; they now read:\n{normalized}"
    );
}

/// The 22 checks that read the old catalog on every path (E4d-R9: rows, params,
/// augmentation and schema), and the three that read no catalog (45-47).
const CATALOG_AND_NO_CATALOG_CHECKS: [&str; 25] = [
    "abs_path_must_be_absolute",
    "backslash_in_abs_path",
    "ads_colon_in_abs_path",
    "dotdot_segment_in_abs_path",
    "abs_path_outside_managed_roots",
    "missing_file",
    "row_behind_file",
    "frontmatter_id_mismatch",
    "frontmatter_id_is_not_a_catalog_id",
    "frontmatter_status_mismatch",
    "backslash_in_git_root",
    "retired_object_still_present",
    "snapshot_drift",
    "params_behind_body",
    "params_status_drift",
    "rendered_region_drift",
    "ledger_defines_nothing",
    "entry_without_definition",
    "augmentation_declared_but_absent",
    "augmentation_declaration_unparseable",
    "sidecar_shape_drift",
    "sidecar_unparseable",
    "declared_root_missing",
    "unregistered_worktree_dir",
    "retired_vector_collection_present",
];

/// A report that refused nothing: checks 1-24 and 45-47 are each a key of `by_check`, the
/// failure fixture's row whose file is gone is reported (`missing_file`, a row check of the
/// old catalog: direct evidence that checks 1-24 ran, not only that their keys were seeded),
/// and the fixture's unterminated fence, a file-grain row of the old catalog, is reported.
/// Its premise is a checkout whose old-catalog rows are kept: an opted-in checkout's caller
/// runs with its rows kept (E6b-R20); otherwise the catalog-row checks are `not_run` there.
fn assert_the_catalog_checks_ran(report: &Value) {
    let by_check = report["summary"]["by_check"].as_object().unwrap();
    for check in CATALOG_AND_NO_CATALOG_CHECKS {
        assert!(
            by_check.contains_key(check),
            "{check} must have run: {by_check:?}"
        );
    }
    assert_eq!(by_check["missing_file"], 1, "{by_check:?}");
    let gone: Vec<&Value> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["check"] == "missing_file")
        .collect();
    assert_eq!(gone.len(), 1, "{gone:?}");
    assert_eq!(gone[0]["artifact_id"], FAILURE_GONE_ROW.0, "{gone:?}");
    assert_eq!(by_check["unterminated_fence"], 1, "{by_check:?}");
}

/// The old catalog's row of the failure fixtures whose file does not exist (Task 3a review
/// m3), so `missing_file` fires once.
const FAILURE_GONE_ROW: (&str, &str, &str, &str) =
    ("f0000000000000ff", "docs/notes/gone.md", "spec", "active");

/// The committed name of the failure fixtures that git can still open (Task 3a review m2):
/// `not_run`'s `scope` must be read from the commit, not written as a literal.
const FAILURE_REPO_NAME: &str = "fg-named";

/// The file-grain fixture for the derived-read failure tests: a row whose file is gone
/// ([`FAILURE_GONE_ROW`]) and, with `named`, a committed `.codescout/repo.toml` naming the
/// checkout [`FAILURE_REPO_NAME`].
fn failure_fixture(
    opt_in: bool,
    named: bool,
) -> (
    tempfile::TempDir,
    PathBuf,
    Vec<crate::librarian::catalog::artifact::ArtifactRow>,
) {
    let repo_toml = format!("name = \"{FAILURE_REPO_NAME}\"\n");
    let files: Vec<(&str, &str)> = if named {
        vec![(".codescout/repo.toml", repo_toml.as_str())]
    } else {
        Vec::new()
    };
    file_grain_fixture_with(opt_in, &files, &[FAILURE_GONE_ROW])
}

/// `summary.not_run` as (check, scope, reason) triples, in order.
fn not_run_of(report: &Value) -> Vec<(String, String, String)> {
    report["summary"]["not_run"]
        .as_array()
        .unwrap_or_else(|| panic!("summary.not_run must be a list: {}", report["summary"]))
        .iter()
        .map(|e| {
            (
                e["check"].as_str().unwrap().to_string(),
                e["scope"].as_str().unwrap().to_string(),
                e["reason"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// The two key checks did not run on the checkout named `scope`, each for a reason that holds
/// `reason_part` and names no absolute path; neither is then a key of `by_check`, whose
/// zero means "ran and found nothing" (E4d-R10, R14). `not_run` holds exactly these two, so
/// its premise is a checkout whose old-catalog rows are kept: an opted-in checkout's caller
/// runs with its rows kept (E6b-R20).
fn assert_the_key_checks_did_not_run(
    report: &Value,
    root: &std::path::Path,
    scope: &str,
    reason_part: &str,
) {
    let not_run = not_run_of(report);
    let checks: Vec<&str> = not_run.iter().map(|(c, _, _)| c.as_str()).collect();
    assert_eq!(checks, ["duplicate_key", "invalid_key"], "{not_run:?}");
    for (_, named, reason) in &not_run {
        assert_eq!(named, scope, "the checkout, by its name: {not_run:?}");
        assert!(reason.contains(reason_part), "{reason}");
        assert!(
            !reason.contains(&*root.to_string_lossy()),
            "no absolute path in a reason: {reason}"
        );
    }
    let by_check = report["summary"]["by_check"].as_object().unwrap();
    assert!(!by_check.contains_key("duplicate_key"), "{by_check:?}");
    assert!(!by_check.contains_key("invalid_key"), "{by_check:?}");
}

/// R14: an opted-in repository whose derived index will not open (bytes that are not a
/// database at the catalog path) still gets its report: checks 1-24 and 45-47 run against the
/// old catalog, and the key checks are named in `summary.not_run` with the refusal and the
/// checkout they did not cover. Run on a checkout that keeps its rows, so its
/// old-catalog rows are kept and its catalog-row checks run (E6b-R20).
// mutation: pass the refusal on (`?`) instead of recording it.
#[tokio::test]
async fn doctor_runs_catalog_checks_and_reports_not_run_when_the_index_will_not_open() {
    use crate::librarian::tools::testfixture::{break_derived_index, BROKEN_INDEX_REFUSAL};

    let (_tmp, root, rows) = failure_fixture(true, true);
    break_derived_index(&root);
    let ctx = file_grain_ctx_rows_kept(&root, &rows);

    let report = call(&ctx, json!({}))
        .await
        .expect("a broken index must not refuse the report");

    assert_the_catalog_checks_ran(&report);
    assert_the_key_checks_did_not_run(&report, &root, FAILURE_REPO_NAME, BROKEN_INDEX_REFUSAL);
}

/// R14 with an index a newer build wrote (`user_version` above this build's schema): the
/// report exists and says the key checks did not run, and why. Run on a checkout that keeps its
/// rows, as the broken-index test above.
#[tokio::test]
async fn doctor_reports_not_run_when_the_derived_index_schema_is_newer() {
    use crate::librarian::derived::guard::CATALOG_NAMES;
    use crate::librarian::derived::schema::{derived_catalog_in, SCHEMA_VERSION};

    let (_tmp, root, rows) = failure_fixture(true, true);
    for name in CATALOG_NAMES {
        let _ = std::fs::remove_file(root.join(name));
    }
    let path = derived_catalog_in(&root);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    let ctx = file_grain_ctx_rows_kept(&root, &rows);

    let report = call(&ctx, json!({}))
        .await
        .expect("an index of a newer schema must not refuse the report");

    assert_the_catalog_checks_ran(&report);
    assert_the_key_checks_did_not_run(
        &report,
        &root,
        FAILURE_REPO_NAME,
        "made by a newer codescout",
    );
}

/// R14 with a repository git cannot open (its config does not parse), opted in at the commit:
/// whether it reads its derived index is not known, so the key checks did not run, and the
/// report says so beside the catalog checks.
#[tokio::test]
async fn doctor_reports_not_run_when_git_cannot_open_an_opted_in_repository() {
    let (_tmp, root, rows) = failure_fixture(true, false);
    std::fs::write(
        root.join(".git/config"),
        "[core\n\trepositoryformatversion = x\n",
    )
    .unwrap();
    let ctx = file_grain_ctx(&root, &rows);

    let report = call(&ctx, json!({}))
        .await
        .expect("a repository git cannot open must not refuse the report");

    assert_the_catalog_checks_ran(&report);
    // Git cannot open it, so its name is its directory's.
    assert_the_key_checks_did_not_run(&report, &root, "fg-repo", "git cannot open the repository");
}

/// The same broken repository, NOT opted in at its commit (Task 2 review I1): doctor gave a
/// report here before E4d and must still give one. The old path's `by_check` key set is kept
/// (the key checks did not run, so they are not keys); `not_run` says they were not run,
/// because whether the repository opted in could not be read.
#[tokio::test]
async fn doctor_gives_a_report_when_git_cannot_open_a_repository_that_has_not_opted_in() {
    let (_tmp, root, rows) = failure_fixture(false, false);
    std::fs::write(
        root.join(".git/config"),
        "[core\n\trepositoryformatversion = x\n",
    )
    .unwrap();
    let ctx = file_grain_ctx(&root, &rows);

    let report = call(&ctx, json!({}))
        .await
        .expect("a repository git cannot open must not refuse the report");

    assert_the_catalog_checks_ran(&report);
    assert_eq!(
        report["summary"]["by_check"].as_object().unwrap().len(),
        Check::ALL.len() - 2,
        "the old path's key set"
    );
    assert_the_key_checks_did_not_run(&report, &root, "fg-repo", "git cannot open the repository");
}

/// `summary.not_run` is present exactly on a run that tried the derived path (R14): an empty
/// list when every derived check ran, and absent on the old path. The derived run has writes
/// off, so its checkout's old-catalog rows are kept and no catalog-row check is `not_run`
/// (E6b-R20).
// mutation: always publish `not_run`; publish it only when non-empty.
#[tokio::test]
async fn not_run_is_an_empty_list_on_a_derived_run_and_absent_on_the_old_path() {
    let (_tmp, root, rows) = file_grain_fixture(true);
    let derived = call(&file_grain_ctx_rows_kept(&root, &rows), json!({}))
        .await
        .unwrap();
    assert_eq!(
        derived["summary"]["not_run"],
        json!([]),
        "{}",
        derived["summary"]
    );
    assert_eq!(derived["summary"]["by_check"]["duplicate_key"], 0);
    assert_eq!(derived["summary"]["by_check"]["invalid_key"], 0);

    let (_tmp_old, old_root, old_rows) = file_grain_fixture(false);
    let old = call(&file_grain_ctx_absent(&old_root, &old_rows), json!({}))
        .await
        .unwrap();
    assert!(
        old["summary"].get("not_run").is_none(),
        "the old path publishes no not_run: {}",
        old["summary"]
    );
}

/// The ten catalog-row checks E6b-R20 does not run on a checkout whose old-catalog rows are
/// no longer kept, spelled as R20 lists them.
pub(super) const ROW_UPKEEP_CHECKS: [&str; 10] = [
    "abs_path_must_be_absolute",
    "backslash_in_abs_path",
    "ads_colon_in_abs_path",
    "dotdot_segment_in_abs_path",
    "abs_path_outside_managed_roots",
    "missing_file",
    "row_behind_file",
    "frontmatter_id_mismatch",
    "frontmatter_id_is_not_a_catalog_id",
    "frontmatter_status_mismatch",
];

/// [`ROW_UPKEEP_CHECKS`] in `Check::ALL` order, the order `summary.not_run` lists them in for
/// one checkout. Every name is a declared check (the list keeps all ten).
pub(super) fn row_upkeep_in_check_order() -> Vec<&'static str> {
    let ordered: Vec<&'static str> = Check::ALL
        .iter()
        .map(|c| c.as_str())
        .filter(|name| ROW_UPKEEP_CHECKS.contains(name))
        .collect();
    assert_eq!(ordered.len(), ROW_UPKEEP_CHECKS.len(), "{ordered:?}");
    ordered
}

/// E6b-R20: on an opted-in checkout in no umbrella, writes on, the old-catalog rows are no
/// longer kept, so the eleven catalog-row checks are `not_run` there, each with
/// `ROWS_NOT_MAINTAINED` and the checkout's name, in `Check::ALL` order, and none is a
/// `by_check` key (they ran on no checkout). The planted row whose file is gone is in no
/// violation, and (T13-R1) in no scope-refusal map and no below-floor count: a row skipped for
/// upkeep is not a row refused by scope. The key checks still ran.
// mutation: never add the row `NotRun`s; key the row checks in `by_check` whatever ran; let
// `admit` tally a skipped row into `scoped_out`.
#[tokio::test]
async fn a_checkout_whose_rows_are_not_maintained_lists_the_eleven_row_checks_as_not_run() {
    use crate::librarian::tools::row_upkeep::{old_rows_maintained, ROWS_NOT_MAINTAINED};

    let (_tmp, root, rows) = failure_fixture(true, true);
    let ctx = file_grain_ctx(&root, &rows);
    assert!(
        !old_rows_maintained(&ctx, &root),
        "precondition: the checkout's rows are not kept"
    );

    let report = call(&ctx, json!({})).await.unwrap();

    let expected: Vec<(String, String, String)> = row_upkeep_in_check_order()
        .into_iter()
        .map(|check| {
            (
                check.to_string(),
                FAILURE_REPO_NAME.to_string(),
                ROWS_NOT_MAINTAINED.to_string(),
            )
        })
        .collect();
    assert_eq!(not_run_of(&report), expected);
    let by_check = report["summary"]["by_check"].as_object().unwrap();
    for check in ROW_UPKEEP_CHECKS {
        assert!(!by_check.contains_key(check), "{check}: {by_check:?}");
    }
    assert_eq!(by_check["duplicate_key"], 0, "the key checks ran");
    assert_eq!(by_check["unterminated_fence"], 1, "the file checks ran");
    let violations = report["violations"].as_array().unwrap();
    assert!(
        violations
            .iter()
            .all(|v| v["artifact_id"] != FAILURE_GONE_ROW.0),
        "the gone row under the stopped checkout is not reported: {violations:#?}"
    );
    let health = &report["catalog_health"];
    assert!(
        health["row_checks_scoped_by_project"].is_null(),
        "a skipped row is not scoped out: {health:#}"
    );
    assert!(
        health["outside_roots_scoped_by_project"].is_null(),
        "{health:#}"
    );
    let floor = &report["summary"]["below_exposure_floor"];
    for side in ["in_scope", "out_of_scope"] {
        for check in ROW_UPKEEP_CHECKS {
            assert!(floor[side][check].is_null(), "{side}.{check}: {floor:#}");
        }
    }
}

/// E6b-R20 on a checkout that keeps its rows: the same checkout, in an umbrella whose other member
/// has no git repository, so the catalog-row checks run again (the gone row is `missing_file`)
/// and nothing is `not_run`.
// mutation: make `old_rows_maintained` answer `false` for a member with no git repository.
#[tokio::test]
async fn a_checkout_that_keeps_its_rows_runs_the_row_checks_again() {
    let (_tmp, root, rows) = failure_fixture(true, true);
    let report = call(&file_grain_ctx_rows_kept(&root, &rows), json!({}))
        .await
        .unwrap();

    assert_the_catalog_checks_ran(&report);
    assert_eq!(
        report["summary"]["not_run"],
        json!([]),
        "{}",
        report["summary"]
    );
}

/// E6b-R20: on a stopped checkout the checks whose state still lives in the catalog keep
/// running: a params row that disagrees with its body under the stopped root is
/// `params_status_drift`, and every check but the eleven is a `by_check` key (params,
/// augmentation, registration, commit and vector checks among them).
// mutation: skip every check's rows under a stopped checkout, not the eleven only.
#[tokio::test]
async fn the_params_and_augmentation_checks_still_run_on_a_stopped_checkout() {
    use super::tests::seed_status_tracker;

    let (_tmp, root, rows) = failure_fixture(true, true);
    let ctx = file_grain_ctx(&root, &rows);
    {
        let cat = ctx.catalog.lock();
        seed_status_tracker(
            &cat,
            "drift",
            &root.join("docs/trackers"),
            "| ID | Task | Status |\n| BL-1 | a task | **done** |\n",
            &[("BL-1", "open")],
            &["open", "done"],
        );
    }

    let report = call(&ctx, json!({})).await.unwrap();

    let by_check = report["summary"]["by_check"].as_object().unwrap();
    for check in Check::ALL {
        let name = check.as_str();
        assert_eq!(
            by_check.contains_key(name),
            !ROW_UPKEEP_CHECKS.contains(&name),
            "{name}: {by_check:?}"
        );
    }
    let drift = rows_of(&report, "params_status_drift");
    assert_eq!(drift.len(), 1, "{drift:?}");
    assert_eq!(drift[0]["artifact_id"], "drift", "{drift:?}");
}

/// The branches of `key_violations` no index can produce or no other test reaches (Task 2
/// review M3): a problem kind the key checks do not report is ignored; an `invalid_key` row
/// naming no path names no document, so it gives no row; a path whose file name the key rule
/// accepts gets the generic sentence with the key the build gave; a `duplicate_key` row with
/// no key still gives a row per holder, each keeping its id (`needs_id`, no key).
// mutation: report an unknown kind; index `rel_paths[0]` unguarded; drop the `Ok(_)` arm's key.
#[test]
fn key_violations_ignores_unknown_kinds_and_rows_that_name_no_document() {
    use crate::librarian::derived::query::ProblemRecord;
    use crate::librarian::tools::doc_ref::OldIds;

    let root = std::path::Path::new("/srv/r");
    let ids = OldIds::for_root(root);
    let problem = |kind: &str, key: Option<&str>, paths: &[&str]| ProblemRecord {
        kind: kind.to_string(),
        key: key.map(str::to_string),
        rel_paths: paths.iter().map(|p| p.to_string()).collect(),
        origin: None,
    };

    let rows = key_violations(
        &[
            problem("entry_unparsed", None, &["docs/a.md"]),
            problem("sidecar_missing", Some("a"), &["docs/a.md"]),
            problem("invalid_key", Some("x"), &[]),
        ],
        &ids,
    );
    assert!(rows.is_empty(), "{rows:?}");

    let rows = key_violations(
        &[problem("invalid_key", Some("fine"), &["docs/fine.md"])],
        &ids,
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, "docs/fine.md");
    assert_eq!(rows[0].key, None);
    assert_eq!(
        rows[0].artifact_id.as_deref(),
        Some(ids.id_for("docs/fine.md").as_str())
    );
    assert_eq!(
        rows[0].detail,
        "the file name of \"docs/fine.md\" gives no valid document key (it gave \"fine\")"
    );

    let rows = key_violations(
        &[problem(
            "duplicate_key",
            None,
            &["docs/a/x.md", "docs/b/x.md"],
        )],
        &ids,
    );
    assert_eq!(rows.len(), 2, "{rows:?}");
    for (row, rel) in rows.iter().zip(["docs/a/x.md", "docs/b/x.md"]) {
        assert_eq!(row.check, "duplicate_key");
        assert_eq!(row.path, rel);
        assert_eq!(row.key, None);
        assert_eq!(row.artifact_id.as_deref(), Some(ids.id_for(rel).as_str()));
        assert!(
            row.detail.contains("docs/a/x.md, docs/b/x.md"),
            "{}",
            row.detail
        );
    }
}

// ---- E4d Task 3b: scans 25-44 read the derived documents of the session's checkout -------

/// The file-grain checks, 25-44 of the E4d scout's table: the checks whose documents come
/// from the derived index on an opted-in run (E4d Task 3b).
const FILE_GRAIN_CHECKS: [&str; 20] = [
    "entry_defined_twice",
    "entry_prefix_declared_twice",
    "cited_prefix_with_no_definer",
    "premature_archive_citation",
    "entry_conditional_past_due",
    "entry_dated_stale",
    "entry_cited_from_outside_but_undeclared",
    "validity_unparseable",
    "terminal_status_with_caveat",
    "terminal_status_without_fix_anchor",
    "fix_anchor_missing_patch_id",
    "non_terminal_status_with_fix_anchor",
    "archived_fix_sha_unresolvable",
    "open_bug_cited_from_source",
    "open_bug_under_live_edit",
    "unterminated_fence",
    "claim_without_claimant",
    "claim_held_by_live_session",
    "claim_held_by_dead_session",
    "claim_unresolvable_here",
];

/// The parity fixture's rows beyond [`FG_ROWS`], one per file it adds.
const PARITY_ROWS: &[(&str, &str, &str, &str)] = &[
    ("f000000000000011", "docs/notes/zz2.md", "spec", "active"),
    (
        "f000000000000012",
        "docs/issues/2026-01-06-live-edit.md",
        "bug",
        "open",
    ),
    (
        "f000000000000013",
        "docs/issues/2026-01-08-live-claim.md",
        "bug",
        "taken",
    ),
    (
        "f000000000000014",
        "docs/issues/2026-01-09-dead-claim.md",
        "bug",
        "taken",
    ),
    (
        "f000000000000015",
        "docs/issues/2026-01-10-unknown-claim.md",
        "bug",
        "taken",
    ),
];

/// A repository at `root` (created) whose one commit, `days_ago` days old, holds `files`;
/// config pinned as `committed_checkout` pins it. Backdated, so a source file it commits has
/// settled (`open_bug_cited_from_source` needs a citation older than its settling window).
fn backdated_checkout(root: &std::path::Path, files: &[(String, String)], days_ago: i64) {
    std::fs::create_dir_all(root).unwrap();
    let repo = git2::Repository::init(root).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("core.autocrlf", "false").unwrap();
    config.set_str("core.excludesFile", "/dev/null").unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let when = git2::Time::new(chrono::Utc::now().timestamp() - days_ago * 86_400, 0);
    let sig = git2::Signature::new("T", "t@example.invalid", &when).unwrap();
    repo.commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[])
        .unwrap();
}

/// The parity fixture: the file-grain fixture's files, opted in, plus what makes the six
/// checks it does not fire fire too: a second citer of `ZZ-N` (27), a commit 30 days old so
/// `src/lib.rs`'s citation of an open bug has settled (38), an uncommitted source file citing
/// another open bug (39), and three claimed `taken` bugs, one per liveness outcome (42-44).
/// The old catalog holds a row for every document.
fn parity_fixture() -> (
    tempfile::TempDir,
    PathBuf,
    Vec<crate::librarian::catalog::artifact::ArtifactRow>,
) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("parity");
    let claim = |title: &str, sid: &str| {
        fg_doc(
            "bug",
            "taken",
            title,
            &format!("claimed_by: {sid}\n"),
            "Body.\n",
        )
    };
    let mut files = fg_files(true);
    files.extend([
        (
            "docs/notes/zz2.md".to_string(),
            fg_doc("spec", "active", "ZZ two", "", "See ZZ-1 and ZZ-2.\n"),
        ),
        (
            "docs/issues/2026-01-06-live-edit.md".to_string(),
            fg_doc("bug", "open", "Live edit", "", "Body.\n"),
        ),
        (
            "docs/issues/2026-01-08-live-claim.md".to_string(),
            claim("Live claim", "sid-live"),
        ),
        (
            "docs/issues/2026-01-09-dead-claim.md".to_string(),
            claim("Dead claim", "sid-dead"),
        ),
        (
            "docs/issues/2026-01-10-unknown-claim.md".to_string(),
            claim("Unknown claim", "sid-unknown"),
        ),
    ]);
    backdated_checkout(&root, &files, 30);
    std::fs::write(
        root.join("src/wip.rs"),
        "// docs/issues/2026-01-06-live-edit.md\npub fn g() {}\n",
    )
    .unwrap();
    let mut rows = fg_rows(&root, FG_ROWS);
    rows.extend(fg_rows(&root, PARITY_ROWS));
    (tmp, root, rows)
}

/// The documents doctor reads for the session's checkout of `ctx`, as `call` gets them: the
/// derived index's, from [`read_derived_checks`].
async fn derived_docs_of(ctx: &ToolContext) -> DocSource {
    match read_derived_checks(ctx, super::super::scope::Scope::Project).await {
        DerivedChecks::Tried { docs, served, .. } => {
            // Whether the index read is `served`, not `not_run`: a checkout whose old-catalog
            // rows are no longer kept lists its catalog-row checks there (E6b-R20).
            assert!(
                served
                    .iter()
                    .all(|s| s.source == super::population::Source::Derived),
                "the derived index must read: {served:?}"
            );
            assert!(
                matches!(*docs, DocSource::Derived { .. }),
                "an opted-in checkout is served from its index"
            );
            *docs
        }
        DerivedChecks::OldPath => panic!("precondition: the repository has opted in"),
    }
}

/// Scans 25-44, run as `call` runs them, over the documents `docs` serves, at `scope=project`;
/// the claim scan with the registries `sessions` and `probe` (no machine-dependent registry).
fn run_file_grain_scans(
    ctx: &ToolContext,
    docs: DocSource,
    sessions: &[PathBuf],
    probe: &dyn crate::librarian::session_registry::ProcProbe,
) -> Vec<Violation> {
    let cat = ctx.catalog.lock();
    let conn = &cat.conn;
    let mut s = scope::DoctorScope::new(super::super::scope::Scope::Project, ctx, conn).unwrap();
    s.serve(docs, conn).unwrap();
    let today = (chrono::Utc::now().date_naive()
        - chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap())
    .num_days();
    let mut v = Vec::new();
    v.extend(scan_entry_defined_twice(&mut s, conn).unwrap());
    v.extend(scan_entry_prefix_declared_twice(&mut s, conn).unwrap());
    v.extend(scan_cited_prefix_with_no_definer(&mut s, conn).unwrap());
    v.extend(scan_premature_archive_citation(conn, &mut s).unwrap());
    v.extend(scan_terminal_status_with_caveat(&mut s, conn).unwrap());
    let indegree = entry_indegree_of(&s, conn).unwrap();
    v.extend(scan_conditional_past_due(&mut s, conn, &indegree).unwrap());
    v.extend(scan_dated_stale(&mut s, conn, &indegree, today).unwrap());
    v.extend(scan_cited_but_undeclared(&mut s, conn, &indegree).unwrap());
    v.extend(scan_validity_unparseable(&mut s, conn).unwrap());
    v.extend(
        scan_archived_fix_sha_unresolvable(ctx, &mut s, conn)
            .unwrap()
            .0,
    );
    v.extend(scan_terminal_status_without_fix_anchor(&mut s, conn).unwrap());
    v.extend(scan_non_terminal_status_with_fix_anchor(&mut s, conn).unwrap());
    v.extend(
        scan_open_bug_cited_from_source(ctx, &mut s, conn)
            .unwrap()
            .0,
    );
    v.extend(scan_unterminated_fence(&mut s, conn).unwrap());
    v.extend(scan_claim_liveness(&mut s, conn, sessions, probe).unwrap());
    v
}

/// `rows` by check: each row's repo-relative path and its detail, with `<root>/` written
/// away in both (an old row names its file by absolute path, a derived row by `rel_path`).
fn rows_by_check(
    rows: &[Violation],
    root: &std::path::Path,
) -> std::collections::BTreeMap<String, Vec<(String, String)>> {
    let prefix = format!("{}/", root.display());
    let mut out: std::collections::BTreeMap<String, Vec<(String, String)>> = Default::default();
    for v in rows {
        out.entry(v.check.clone()).or_default().push((
            v.path.strip_prefix(&prefix).unwrap_or(&v.path).to_string(),
            v.detail.replace(&prefix, ""),
        ));
    }
    out
}

/// E4d Task 3b, the parity test: over one checkout whose files make EACH of checks 25-44 fire,
/// the old catalog's rows and the derived index's documents give the same rows, check by
/// check: the same files, in the same order, with the same details once the root is written
/// away. Each check is asserted to fire on the old catalog first, so the comparison is never
/// one of two empty lists.
// mutation: the derived population drops one document (`DocSource::derived`, `docs.pop()`);
// name the derived rows with `abs_path` and the old id unconditionally.
#[tokio::test]
async fn file_grain_checks_find_the_same_rows_from_either_population() {
    let (_tmp, root, rows) = parity_fixture();
    let ctx = file_grain_ctx(&root, &rows);
    let registry = tempfile::tempdir().unwrap();
    let sessions = seed_session(registry.path(), "sid-live", 4242, "555");
    assert_eq!(
        seed_session(registry.path(), "sid-dead", 4343, "777"),
        sessions,
        "one registry holds both sessions"
    );
    let probe = TestProbe {
        live_pid: Some(4242),
        starttime: "555".into(),
    };
    let docs = derived_docs_of(&ctx).await;
    let sessions = [sessions];

    let old = rows_by_check(
        &run_file_grain_scans(&ctx, DocSource::Old, &sessions, &probe),
        &root,
    );
    let derived_rows = run_file_grain_scans(&ctx, docs, &sessions, &probe);
    // The control that the comparison below is between two populations: every derived row
    // names a document of the index by its rel_path, so none came from the old catalog.
    assert!(
        derived_rows.iter().all(|v| !v.path.starts_with('/')),
        "the derived run reads the derived documents: {derived_rows:#?}"
    );
    let derived = rows_by_check(&derived_rows, &root);

    for check in FILE_GRAIN_CHECKS {
        let from_old = old.get(check).cloned().unwrap_or_default();
        assert!(
            !from_old.is_empty(),
            "the fixture must make {check} fire on the old catalog: {old:#?}"
        );
        assert_eq!(
            derived.get(check).cloned().unwrap_or_default(),
            from_old,
            "{check}: the derived documents must give the old catalog's rows"
        );
    }
    let checks: Vec<&String> = derived.keys().chain(old.keys()).collect();
    assert!(
        checks
            .iter()
            .all(|c| FILE_GRAIN_CHECKS.contains(&c.as_str())),
        "only scans 25-44 ran: {checks:?}"
    );
}

/// The rows of `report` whose check is `check`.
fn report_rows<'a>(report: &'a Value, check: &str) -> Vec<&'a Value> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["check"] == check)
        .collect()
}

/// E4d-R3 on an opted-in report: every row of checks 25-44 names its document by `path` =
/// the repo-relative `rel_path` and by its `key`, and carries no `artifact_id` where the key
/// addresses the document (every key of this fixture is held once); no detail names the
/// root. The fence row is spelled out.
#[tokio::test]
async fn a_derived_doctor_row_names_the_document_by_key_and_rel_path() {
    use crate::librarian::identity::key::key_of;

    let (_tmp, root, rows) = file_grain_fixture(true);
    let report = call(&file_grain_ctx(&root, &rows), json!({}))
        .await
        .unwrap();

    let fence = report_rows(&report, "unterminated_fence");
    assert_eq!(fence.len(), 1, "{fence:?}");
    assert_eq!(fence[0]["path"], "docs/notes/fence.md");
    assert_eq!(fence[0]["key"], "fence");
    assert!(fence[0]["artifact_id"].is_null(), "{}", fence[0]);

    let mut seen = 0;
    for check in FILE_GRAIN_CHECKS {
        for row in report_rows(&report, check) {
            seen += 1;
            let path = row["path"].as_str().unwrap();
            assert!(
                !path.starts_with('/') && root.join(path).is_file(),
                "{check}: path is the rel_path of a file: {row}"
            );
            assert_eq!(
                row["key"],
                key_of(path).unwrap().as_str(),
                "{check}: the document's key: {row}"
            );
            assert!(
                row["artifact_id"].is_null(),
                "{check}: a key held once addresses the document: {row}"
            );
            assert!(
                !row["detail"]
                    .as_str()
                    .unwrap()
                    .contains(&*root.to_string_lossy()),
                "{check}: no absolute path in a detail: {row}"
            );
        }
    }
    assert_eq!(seen, 17, "the fixture's 17 file-grain rows: {report:#}");
}

/// E4d-R3: a row about a document whose key another document of the checkout also holds
/// keeps its old id (the key names neither alone), beside its key and rel_path. Both files
/// are outside the old catalog, so the rows come from the derived index alone.
#[tokio::test]
async fn a_shared_key_row_keeps_id() {
    use crate::librarian::tools::doc_ref::OldIds;

    let fence = fg_doc("spec", "active", "Dup", "", "```\nnever closed\n");
    let (_tmp, root, rows) = file_grain_fixture_with(
        true,
        &[("docs/a/dup.md", &fence), ("docs/b/dup.md", &fence)],
        &[],
    );
    let report = call(&file_grain_ctx(&root, &rows), json!({}))
        .await
        .unwrap();

    let ids = OldIds::for_root(&root);
    let fences = report_rows(&report, "unterminated_fence");
    let shared: Vec<&&Value> = fences.iter().filter(|v| v["key"] == "dup").collect();
    assert_eq!(shared.len(), 2, "{fences:?}");
    for (row, rel) in shared.iter().zip(["docs/a/dup.md", "docs/b/dup.md"]) {
        assert_eq!(row["path"], rel);
        assert_eq!(row["artifact_id"], ids.id_for(rel).as_str(), "{row}");
    }
    let unique = fences
        .iter()
        .find(|v| v["path"] == "docs/notes/fence.md")
        .unwrap();
    assert!(
        unique["artifact_id"].is_null(),
        "the control: a key held once drops the id: {unique}"
    );
}

/// The derived population replaces only the session checkout's rows: an old-catalog row of a
/// linked worktree nested under the root (`.worktrees/wt`, whose own `.git` sits below the
/// root, and which the main checkout's index does not hold) stays, from the old catalog and
/// named the old way, until the fan-out reads that checkout's own index.
// mutation: drop every old-catalog row under the root, nested checkout or not.
#[tokio::test]
async fn a_nested_checkouts_rows_stay_on_the_old_catalog_on_the_derived_path() {
    const NESTED: &str = ".worktrees/wt/docs/notes/wt-fence.md";
    let (_tmp, root, mut rows) = file_grain_fixture(true);
    let wt = root.join(".worktrees/wt");
    std::fs::create_dir_all(wt.join("docs/notes")).unwrap();
    std::fs::write(wt.join(".git"), "gitdir: /nowhere\n").unwrap();
    // Ignored in the main checkout, as a project's `.worktrees/` is.
    std::fs::write(root.join(".worktrees/.gitignore"), "*\n").unwrap();
    std::fs::write(
        root.join(NESTED),
        fg_doc("spec", "active", "Wt fence", "", "```\nnever closed\n"),
    )
    .unwrap();
    rows.extend(fg_rows(
        &root,
        &[("f0000000000000aa", NESTED, "spec", "active")],
    ));

    let report = call(&file_grain_ctx(&root, &rows), json!({}))
        .await
        .unwrap();

    let fences = report_rows(&report, "unterminated_fence");
    let paths: Vec<&str> = fences.iter().map(|v| v["path"].as_str().unwrap()).collect();
    let nested = root.join(NESTED).to_string_lossy().into_owned();
    assert_eq!(
        paths,
        [nested.as_str(), "docs/notes/fence.md"],
        "the nested checkout's row from the catalog, the session's own document from the \
             index (in file order: `.worktrees` sorts before `docs`)"
    );
    assert_eq!(
        fences[0]["artifact_id"], "f0000000000000aa",
        "{}",
        fences[0]
    );
    assert!(fences[0].get("key").is_none(), "{}", fences[0]);
}

/// The nesting rule of the derived population (Task 3b review I1), on every host: only a git
/// root strictly below the session root is another checkout. The same location in another
/// spelling (the catalog's Windows `//?/C:/…` against `\\?\C:\…`, a trailing separator) is the
/// session's own checkout, and a sibling sharing the root's prefix is neither nested nor the
/// root. `native` is the comparison this host runs (`comparable_path`); `windows` is what
/// `comparable_path` runs on Windows (`windows_comparable`, trailing separators trimmed), so
/// the Windows spellings are checked on a Unix CI host too.
// mutation (run 2026-11-21): decide by plain `git_root != root`: red, first at the sibling
// case (`/r/co` vs `/r/co2`: true, want false).
#[test]
fn a_nested_checkout_is_a_git_root_strictly_below_the_root_in_any_spelling() {
    use std::path::Path;
    let native = super::super::comparable_path;
    let windows = super::super::windows_comparable_bytes;
    for (root, git_root, nested, why) in [
        ("/r/co", "/r/co", false, "the root itself"),
        (
            "/r/co",
            "/r/co/",
            false,
            "the root with a trailing separator",
        ),
        (
            "/r/co/",
            "/r/co",
            false,
            "a root spelled with a trailing separator",
        ),
        (
            "/r/co",
            "/r/co/.worktrees/wt",
            true,
            "a worktree below the root",
        ),
        (
            "/r/co",
            "/r/co2",
            false,
            "a sibling sharing the root's prefix",
        ),
        ("/r/co", "/r", false, "the root's parent"),
    ] {
        assert_eq!(
            nested_checkout(Path::new(root), Path::new(git_root), native),
            nested,
            "native: {why} ({root} vs {git_root})"
        );
        assert_eq!(
            nested_checkout(Path::new(root), Path::new(git_root), windows),
            nested,
            "windows rule: {why} ({root} vs {git_root})"
        );
    }
    for (root, git_root, nested, why) in [
        (
            r"\\?\C:\x",
            "//?/C:/x",
            false,
            "one root, the session's and the catalog's spelling",
        ),
        (
            r"\\?\C:\x\",
            "//?/C:/x",
            false,
            "the same, with a trailing separator",
        ),
        (
            r"\\?\C:\x",
            "//?/C:/x/.worktrees/wt",
            true,
            "a worktree, catalog spelling",
        ),
        (
            r"\\?\C:\x",
            "//?/C:/x2",
            false,
            "a sibling sharing the prefix, catalog spelling",
        ),
    ] {
        assert_eq!(
            nested_checkout(Path::new(root), Path::new(git_root), windows),
            nested,
            "windows rule: {why} ({root} vs {git_root})"
        );
    }
}

/// Review t3bm11: the rule the production call sites pass is `comparable_path`, pinned on a
/// Linux host by a trailing separator, which raw bytes answer the other way: a root spelled with
/// one still holds its worktree and its files, and the root with one appended is the root itself,
/// not a checkout nested below it.
// mutation: make `nested_in` or `holds` compare the raw bytes of the two paths.
#[test]
fn the_production_nesting_and_holding_rules_compare_spellings_not_bytes() {
    use std::path::Path;
    assert!(nested_in(
        Path::new("/r/co/"),
        Path::new("/r/co/.worktrees/wt")
    ));
    assert!(!nested_in(Path::new("/r/co"), Path::new("/r/co/")));
    assert!(holds(Path::new("/r/co/"), Path::new("/r/co/docs/a.md")));
    assert!(holds(Path::new("/r/co"), Path::new("/r/co/")));
    assert!(!holds(Path::new("/r/co"), Path::new("/r/co2/a.md")));
}

/// Review t3bm7: [`run_file_grain_scans`] runs exactly the file-grain scans, those whose body
/// takes its population from `scope.documents(`, and `call` runs each of them, so a scan added to
/// `call` and not to the parity helper fails here rather than going uncompared.
// mutation: drop one scan from `run_file_grain_scans`.
#[test]
fn run_file_grain_scans_runs_every_file_grain_scan_of_call() {
    let doctor = include_str!("../doctor.rs");
    let production = &doctor[..doctor.find("#[cfg(test)]").unwrap()];
    let body_of = |src: &'static str, start: usize| {
        let end = src[start..].find("\n}\n").map_or(src.len(), |e| start + e);
        &src[start..end]
    };
    let fn_re = regex::Regex::new(r"(?m)^fn (scan_[a-z_]+)\(").unwrap();
    let file_grain: std::collections::BTreeSet<String> = fn_re
        .captures_iter(production)
        .filter(|c| body_of(doctor, c.get(0).unwrap().start()).contains("scope.documents("))
        .map(|c| c[1].to_string())
        .collect();
    assert_eq!(file_grain.len(), 15, "scans 25-44: {file_grain:?}");

    let call_body = body_of(doctor, production.find("pub async fn call(").unwrap());
    let scans: Vec<(String, &str)> = fn_re
        .captures_iter(production)
        .map(|c| (c[1].to_string(), body_of(doctor, c.get(0).unwrap().start())))
        .collect();
    // The name `call` runs a file-grain scan by: its own, or the scan that wraps it.
    let entry = |scan: &str| -> String {
        if call_body.contains(&format!("{scan}(")) {
            return scan.to_string();
        }
        scans
            .iter()
            .find(|(wrapper, body)| {
                body.contains(&format!("{scan}(")) && call_body.contains(&format!("{wrapper}("))
            })
            .map(|(wrapper, _)| wrapper.clone())
            .unwrap_or_else(|| panic!("{scan} is not run by `call`"))
    };
    let expected: std::collections::BTreeSet<String> =
        file_grain.iter().map(|scan| entry(scan)).collect();

    let tests = include_str!("derived_tests.rs");
    let helper = body_of(tests, tests.find("\nfn run_file_grain_scans(").unwrap() + 1);
    let call_re = regex::Regex::new(r"\b(scan_[a-z_]+)\(").unwrap();
    let run: std::collections::BTreeSet<String> = call_re
        .captures_iter(helper)
        .map(|c| c[1].to_string())
        .collect();
    assert_eq!(
        run, expected,
        "run_file_grain_scans and `call`'s file-grain scans differ"
    );
}

/// The derived index reads the checkout, not the catalog: a bug record the old catalog does
/// not hold is checked on the derived path (its caveat and its missing fix anchor are
/// reported) and is invisible on the old one.
#[tokio::test]
async fn a_bug_record_outside_the_catalog_is_still_checked_on_the_derived_path() {
    const REL: &str = "docs/issues/2026-01-07-uncatalogued.md";
    let bug = fg_doc(
        "bug",
        "fixed",
        "Uncatalogued",
        "unverified: \"never re-run\"\n",
        "Body.\n",
    );
    let checks = [
        "terminal_status_with_caveat",
        "terminal_status_without_fix_anchor",
    ];

    let (_tmp, root, rows) = file_grain_fixture_with(true, &[(REL, &bug)], &[]);
    let derived = call(&file_grain_ctx(&root, &rows), json!({}))
        .await
        .unwrap();
    for check in checks {
        let paths: Vec<&Value> = report_rows(&derived, check)
            .iter()
            .map(|v| &v["path"])
            .collect();
        assert!(paths.contains(&&json!(REL)), "{check}: {paths:?}");
    }

    let (_tmp_old, old_root, old_rows) = file_grain_fixture_with(false, &[(REL, &bug)], &[]);
    // E7e-1: a checkout that has not opted in contributes no old-catalog row to any check, so
    // not even the catalogued record is reported.
    let unopted = call(&file_grain_ctx(&old_root, &old_rows), json!({}))
        .await
        .unwrap();
    for check in checks {
        let rows = report_rows(&unopted, check);
        assert!(rows.is_empty(), "{check}: {rows:?}");
    }
    // The old arm (`Absent`, which E7e-5 deletes) still reads the catalog: only the catalogued
    // record, never the one outside it.
    let old = call(&file_grain_ctx_absent(&old_root, &old_rows), json!({}))
        .await
        .unwrap();
    for check in checks {
        let rows = report_rows(&old, check);
        assert_eq!(
            rows.len(),
            1,
            "{check}: only the catalogued record: {rows:?}"
        );
        assert!(
            !rows[0]["path"].as_str().unwrap().ends_with(REL),
            "{rows:?}"
        );
    }
}

/// Ruling P14, `terminal_status_with_caveat` on the derived path: a `TRACKED` home named by a
/// 16-hex id is an old id, resolved to the document of this checkout with that old id, and
/// failing that through the old catalog by id; a home named by a key is resolved through the
/// derived index. Silent while the home is open, reported once it is closed or found nowhere.
/// The old path keeps its rule (the catalog by id; a key is no id), so there the homes the
/// catalog lacks are all reported.
// mutation: skip the derived old-id lookup; skip the key lookup; skip the catalog fallback.
#[tokio::test]
async fn terminal_status_with_caveat_resolves_a_tracked_home_by_old_id_and_by_key_on_the_derived_path(
) {
    use crate::librarian::tools::doc_ref::OldIds;

    let bugs = |root: &std::path::Path| {
        let id = |rel: &str| OldIds::for_root(root).id_for(rel);
        let tracked = |caveat: String| {
            fg_doc(
                "bug",
                "fixed",
                "Tracked",
                &format!("unverified: \"{caveat}\"\n"),
                "Body.\n",
            )
        };
        vec![
            (
                "docs/plans/home-open.md".to_string(),
                fg_doc("plan", "active", "Home open", "", "Work.\n"),
            ),
            (
                "docs/plans/home-closed.md".to_string(),
                fg_doc("plan", "done", "Home closed", "", "Done.\n"),
            ),
            (
                "docs/issues/2026-02-01-by-id-open.md".to_string(),
                tracked(format!("TRACKED {} — rest", id("docs/plans/home-open.md"))),
            ),
            (
                "docs/issues/2026-02-02-by-id-closed.md".to_string(),
                tracked(format!("TRACKED {}", id("docs/plans/home-closed.md"))),
            ),
            (
                "docs/issues/2026-02-03-by-key-open.md".to_string(),
                tracked("TRACKED home-open — rest".to_string()),
            ),
            (
                "docs/issues/2026-02-04-by-key-closed.md".to_string(),
                tracked("TRACKED home-closed".to_string()),
            ),
            (
                "docs/issues/2026-02-05-by-catalog-id.md".to_string(),
                tracked("TRACKED aaaaaaaaaaaaaaaa".to_string()),
            ),
            (
                "docs/issues/2026-02-06-nowhere.md".to_string(),
                tracked("TRACKED cccccccccccccccc".to_string()),
            ),
        ]
    };
    let reported = |report: &Value| -> Vec<(String, String)> {
        report_rows(report, "terminal_status_with_caveat")
            .iter()
            .filter_map(|v| {
                let path = v["path"].as_str().unwrap();
                let name = path.rsplit('/').next().unwrap();
                name.starts_with("2026-02-").then(|| {
                    (
                        name.trim_end_matches(".md").to_string(),
                        v["detail"].as_str().unwrap().to_string(),
                    )
                })
            })
            .collect()
    };
    // A home only the old catalog holds: another checkout's open plan.
    let with_catalog_home = |root: &std::path::Path, mut rows: Vec<_>| {
        rows.push(
            TestArtifactRowBuilder::new("aaaaaaaaaaaaaaaa")
                .with_abs_path(root.parent().unwrap().join("elsewhere/home.md"))
                .with_kind("plan")
                .with_status("active")
                .build(),
        );
        rows
    };
    // The old catalog holds the bug records (the old path reads no other) and none of the
    // homes of this checkout.
    let bug_rows: Vec<(&str, &str, &str, &str)> = [
        ("e000000000000001", "docs/issues/2026-02-01-by-id-open.md"),
        ("e000000000000002", "docs/issues/2026-02-02-by-id-closed.md"),
        ("e000000000000003", "docs/issues/2026-02-03-by-key-open.md"),
        (
            "e000000000000004",
            "docs/issues/2026-02-04-by-key-closed.md",
        ),
        (
            "e000000000000005",
            "docs/issues/2026-02-05-by-catalog-id.md",
        ),
        ("e000000000000006", "docs/issues/2026-02-06-nowhere.md"),
    ]
    .into_iter()
    .map(|(id, rel)| (id, rel, "bug", "fixed"))
    .collect();

    let (_tmp, root, rows) = file_grain_fixture_at(true, bugs, &bug_rows);
    let rows = with_catalog_home(&root, rows);
    let derived = reported(
        &call(&file_grain_ctx(&root, &rows), json!({}))
            .await
            .unwrap(),
    );
    let names: Vec<&str> = derived.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "2026-02-02-by-id-closed",
            "2026-02-04-by-key-closed",
            "2026-02-06-nowhere"
        ],
        "{derived:#?}"
    );
    assert!(
        derived[0].1.contains("whose status is `done`"),
        "{derived:?}"
    );
    assert!(
        derived[1].1.contains("`home-closed`") && derived[1].1.contains("`done`"),
        "{derived:?}"
    );
    assert!(
        derived[2].1.contains("resolves to no artifact"),
        "{derived:?}"
    );

    let (_tmp_old, old_root, old_rows) = file_grain_fixture_at(false, bugs, &bug_rows);
    let old_rows = with_catalog_home(&old_root, old_rows);
    let old = reported(
        &call(&file_grain_ctx_absent(&old_root, &old_rows), json!({}))
            .await
            .unwrap(),
    );
    let names: Vec<&str> = old.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "2026-02-01-by-id-open",
            "2026-02-02-by-id-closed",
            "2026-02-03-by-key-open",
            "2026-02-04-by-key-closed",
            "2026-02-06-nowhere"
        ],
        "the old path: the catalog by id only: {old:#?}"
    );
}

/// Ruling P15: on the derived path `entry_prefix_declared_twice` names the rival ledger by its
/// `rel_path` (G6: no absolute path as a document reference); the old path names it by its
/// absolute path, as it did (its bytes are pinned by the old-path snapshot).
#[tokio::test]
async fn entry_prefix_declared_twice_names_its_rival_by_rel_path_on_the_derived_path() {
    let rival_of = |report: &Value| -> String {
        report_rows(report, "entry_prefix_declared_twice")
            .iter()
            .find(|v| v["path"].as_str().unwrap().ends_with("docs/trackers/q1.md"))
            .map(|v| v["detail"].as_str().unwrap().to_string())
            .unwrap_or_else(|| panic!("no q1 row: {report:#}"))
    };

    let (_tmp, root, rows) = file_grain_fixture(true);
    let derived = rival_of(
        &call(&file_grain_ctx(&root, &rows), json!({}))
            .await
            .unwrap(),
    );
    assert!(
        derived.contains("claimed in this repository by docs/trackers/q2.md."),
        "{derived}"
    );
    assert!(!derived.contains(&*root.to_string_lossy()), "{derived}");

    let (_tmp_old, old_root, old_rows) = file_grain_fixture(false);
    let old = rival_of(
        &call(&file_grain_ctx_absent(&old_root, &old_rows), json!({}))
            .await
            .unwrap(),
    );
    assert!(
        old.contains(&format!(
            "claimed in this repository by {}.",
            old_root.join("docs/trackers/q2.md").display()
        )),
        "{old}"
    );
}

/// Whether one sentence of `text` (split at ". ") holds every one of `needles`.
fn a_sentence_holds(text: &str, needles: &[&str]) -> bool {
    text.split(". ")
        .any(|sentence| needles.iter().all(|n| sentence.contains(n)))
}

/// E4d Task 5: the guide sections a `doctor` call is delivered state what its derived-path report
/// holds, read from the code and not copied: every `summary` field a derived run adds to the old
/// path's, the two key checks, every `served` source, the unit `by_check.duplicate_key` counts
/// (one row per holder, P11), when a key check is a `by_check` key (P18), and which store serves a
/// `pending` or `failed` checkout (P17).
// mutation: delete the derived-path paragraph of the librarian guide's doctor section.
#[tokio::test]
async fn the_guide_a_doctor_call_is_delivered_names_the_derived_report_the_code_gives() {
    use super::population::Source;
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::tools::testfixture::{derived_ctx, plain};
    use std::collections::BTreeSet;

    let guide: String = crate::prompts::guide_index::GUIDE_INDEX
        .match_sections("librarian", Some("librarian.doctor"), &json!({}))
        .iter()
        .map(|s| s.body)
        .collect();
    assert!(!guide.is_empty(), "doctor is delivered librarian sections");

    let (_tmp, root) = opted_in(&[("docs/a/dup.md", KEY_DOC), ("docs/b/dup.md", KEY_DOC)]);
    let derived = call(&derived_ctx(plain(&root), &[]), json!({}))
        .await
        .unwrap();
    let old_tmp = tempfile::tempdir().unwrap();
    let old = call(&file_grain_ctx_absent(old_tmp.path(), &[]), json!({}))
        .await
        .unwrap();

    let keys = |r: &Value| -> BTreeSet<String> {
        r["summary"].as_object().unwrap().keys().cloned().collect()
    };
    let added: Vec<String> = keys(&derived).difference(&keys(&old)).cloned().collect();
    assert!(
        !added.is_empty(),
        "a derived run adds summary fields: {derived:#}"
    );
    for field in &added {
        assert!(
            guide.contains(&format!("summary.{field}")),
            "the guide names `summary.{field}`, which a derived run gives:\n{guide}"
        );
    }
    for check in Check::ALL.iter().filter(|c| c.is_derived_path_only()) {
        assert!(
            guide.contains(&format!("`{}`", check.as_str())),
            "the guide names the key check `{}`:\n{guide}",
            check.as_str()
        );
    }
    for source in [
        Source::Derived,
        Source::NotOptedIn,
        Source::Pending,
        Source::Failed,
    ] {
        let value = serde_json::to_value(source).unwrap();
        let value = value.as_str().unwrap();
        assert!(
            guide.contains(&format!("`{value}`")),
            "the guide names the served source `{value}`:\n{guide}"
        );
    }

    let holders = rows_of(&derived, "duplicate_key").len();
    assert_eq!(holders, 2, "{derived:#}");
    assert_eq!(derived["summary"]["by_check"]["duplicate_key"], holders);
    assert!(
        a_sentence_holds(&guide, &["duplicate_key", "holder"]),
        "the guide gives the unit `by_check.duplicate_key` counts:\n{guide}"
    );
    assert!(
        a_sentence_holds(
            &guide,
            &["by_check", "at least one checkout", "summary.not_run"]
        ),
        "the guide says when a key check is a `by_check` key:\n{guide}"
    );
    // Fix 1 (I1, P25): the exact clauses, so a wrong sentence with the same words fails. The
    // guide wraps lines, so the clauses are matched on whitespace-collapsed text.
    let flat = guide.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("are `by_check` keys once they ran on at least one checkout"),
        "the guide says when a key check is a `by_check` key:\n{guide}"
    );
    assert!(
        flat.contains("`pending` and `failed` are checked on the old catalog"),
        "the guide says which store serves a pending or failed checkout:\n{guide}"
    );
    assert!(
        flat.contains("A `not_opted_in` checkout contributes no old-catalog row to any check"),
        "the guide says what a checkout that has not opted in gets:\n{guide}"
    );
    assert!(
        a_sentence_holds(&guide, &["`pending`", "old catalog"]),
        "the guide says which store serves a pending or failed checkout:\n{guide}"
    );
}

/// E7e-1 Task 3 (R2): doctor on a checkout that has not opted in reports the state instead of
/// checking the old catalog: `summary.served` has the checkout as `not_opted_in`, one remedy line
/// names the line to commit, and no row-upkeep check runs: the old row of a file that is gone
/// (which `missing_file` would report on the old path) is in no violation, no `by_check` key and no
/// `not_run` entry.
// mutation: return `DerivedChecks::OldPath` for a Checkout context that has not opted in; leave
// the checkout out of `stopped`; leave `summary.not_opted_in_remedy` out.
#[tokio::test]
async fn doctor_on_a_checkout_that_has_not_opted_in_reports_the_line_to_commit_and_runs_no_row_check(
) {
    use crate::librarian::derived::testkit::committed_checkout;

    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    committed_checkout(
        &root,
        &[
            ("docs/a.md", KEY_DOC),
            ("docs/fence.md", UNCLOSED_FENCE_DOC),
        ],
    );
    let ctx = project_ctx(&root);
    art_upsert(
        &ctx.catalog.lock(),
        &crate::librarian::tools::find_derived::find_derived_tests::old_row(
            &root,
            "docs/fence.md",
            "OLD-FENCE",
        ),
    )
    .unwrap();
    art_upsert(
        &ctx.catalog.lock(),
        &crate::librarian::tools::find_derived::find_derived_tests::old_row(
            &root,
            "docs/gone.md",
            "OLD-ONLY",
        ),
    )
    .unwrap();
    assert!(
        crate::librarian::tools::derived_checkout(&ctx)
            .unwrap()
            .is_none(),
        "precondition: a checkout that has not opted in"
    );
    let name = crate::librarian::derived::fanout::checkout_name(&root);

    let report = call(&ctx, json!({})).await.unwrap();

    assert_eq!(
        report["summary"]["served"],
        json!([{"member": name, "source": "not_opted_in"}]),
        "{}",
        report["summary"]
    );
    let remedy = report["summary"]["not_opted_in_remedy"]
        .as_str()
        .unwrap_or_else(|| panic!("one remedy line: {}", report["summary"]));
    assert!(remedy.contains("/.codescout/derived.db*"), "{remedy}");
    assert!(remedy.contains(".gitignore"), "{remedy}");
    assert!(!remedy.contains('\n'), "one line: {remedy}");
    assert!(
        !remedy.contains(root.to_str().unwrap()) && !remedy.contains(tmp.path().to_str().unwrap()),
        "no absolute path: {remedy}"
    );
    let row_upkeep: Vec<&str> = Check::ALL
        .iter()
        .filter(|c| c.is_row_upkeep())
        .map(|c| c.as_str())
        .collect();
    assert_eq!(row_upkeep.len(), ROW_UPKEEP_CHECKS.len());
    assert!(
        rows_of(&report, "unterminated_fence").is_empty(),
        "no finding is read from an old row of a checkout that has not opted in: {}",
        report["violations"]
    );
    assert_eq!(report["summary"]["total"], 0, "{}", report["violations"]);
    for check in &row_upkeep {
        assert!(
            report["summary"]["by_check"].get(*check).is_none(),
            "{check} is a by_check key: row checks did not run"
        );
        assert!(rows_of(&report, check).is_empty(), "{check} ran: {report}");
    }
    assert!(
        !report.to_string().contains("OLD-ONLY")
            && !report["violations"].to_string().contains("gone.md"),
        "the old row is not read: {}",
        report["violations"]
    );
    for (check, _, _) in not_run_of(&report) {
        assert!(!row_upkeep.contains(&check.as_str()), "{check}");
    }
}
