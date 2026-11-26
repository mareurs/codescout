//! Pins that a collection readme written by hand with a key outside the schema
//! (`box_note: x`) is read by the lifecycle readers as if the key were absent.
//! `doc(create)` of a collection still refuses it (`collection_readme` takes only `SCHEMA_KEYS`).
//! `commit` is now a schema key with its own tests in src/librarian/lifecycle/schema.rs, so it
//! is no longer an example of an unknown key. The control and the bad-commit test show the same
//! readers do refuse a malformed schema key, so the first test could have failed.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use serde_json::json;
use tempfile::TempDir;

use super::create::call;
use super::ToolContext;
use crate::librarian::lifecycle::checks::{CheckPolicy, Finding};
use crate::librarian::lifecycle::collection::load_collection;
use crate::librarian::lifecycle::hot_view::hot_view;
use crate::librarian::lifecycle::scan::lifecycle_findings;

const README: &str = "docs/boxes/d/d/readme.md";
const BOX_README: &str = "docs/boxes/d/readme.md";

fn readme(extra: &str) -> String {
    format!(
        "---\ntitle: Named\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {{open: open, done: terminal}}\n\
         initial_status: open\nkey_style: name\n{extra}---\n\n# Named\n"
    )
}

/// A temp directory that is the top level of an opted-in checkout (E7c-1, R1) holding the readme
/// of the collection `d/d` and the readme of its box `d`.
fn checkout(readme_text: &str) -> TempDir {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join(README);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, readme_text).unwrap();
    std::fs::write(
        tmp.path().join(BOX_README),
        crate::librarian::lifecycle::testkit::BOX,
    )
    .unwrap();
    crate::librarian::derived::testkit::committed_checkout(
        tmp.path(),
        &[(
            ".gitignore",
            &format!("{}\n", crate::librarian::derived::guard::IGNORE_LINE),
        )],
    );
    tmp
}

fn mk_ctx(root: &Path) -> ToolContext {
    crate::librarian::tools::testfixture::derived_ctx(
        crate::librarian::tools::testfixture::plain(root),
        &[],
    )
}

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 17).unwrap()
}

#[tokio::test]
async fn an_extra_readme_key_is_ignored_by_every_lifecycle_reader() {
    let tmp = checkout(&readme("box_note: x\n"));
    let root = tmp.path();
    let ctx = mk_ctx(root);

    let v = call(
        &ctx,
        json!({"collection": "d", "kind": "decision", "title": "Pick X", "extra": {}}),
    )
    .await
    .unwrap();
    assert_eq!(v["key"], json!("pick-x"), "{v}");

    let loaded = load_collection(root, "d").unwrap();
    let view = hot_view(&loaded, today(), &BTreeMap::new()).unwrap();
    assert_eq!(view.hot, 1, "the new open entry is hot: {view:?}");

    let report = lifecycle_findings(root, today(), &CheckPolicy::default()).unwrap();
    assert!(
        !report
            .findings
            .iter()
            .any(|f| matches!(f, Finding::CollectionInvalid { .. })),
        "{:?}",
        report.findings
    );
}

#[test]
fn control_a_malformed_schema_key_is_refused_by_the_same_readers() {
    let tmp = checkout(&readme("review_every: soon\n"));
    let root = tmp.path();

    assert!(
        load_collection(root, "d").is_err(),
        "a bad review_every loads"
    );
    let report = lifecycle_findings(root, today(), &CheckPolicy::default()).unwrap();
    assert!(
        report
            .findings
            .iter()
            .any(|f| matches!(f, Finding::CollectionInvalid { .. })),
        "{:?}",
        report.findings
    );
}

#[test]
fn a_bad_commit_value_is_refused_by_the_same_readers() {
    let tmp = checkout(&readme("commit: yes\n"));
    let root = tmp.path();

    assert!(load_collection(root, "d").is_err(), "a bad commit loads");
    let report = lifecycle_findings(root, today(), &CheckPolicy::default()).unwrap();
    assert!(
        report
            .findings
            .iter()
            .any(|f| matches!(f, Finding::CollectionInvalid { .. })),
        "{:?}",
        report.findings
    );
}
