//! The derived arm of `doc(update)` (E6a Task 2b): on an opted-in checkout the call resolves its
//! key over the derived index, edits the file in the session's own checkout, forks nothing in a
//! linked worktree and writes no `field_patch` event.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, TestToolContextBuilder, Tool, ToolContext};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::open_fresh;
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::tools::testfixture::{
    break_derived_index, derived_ctx, id_at, plain, BROKEN_INDEX_REFUSAL,
};
use crate::librarian::workspace::Root;

fn spec_text(title: &str) -> String {
    format!("---\nkind: spec\ntitle: {title}\nstatus: draft\n---\n\n# {title}\n\ncontent\n")
}

async fn update(ctx: &ToolContext, id: &str, patch: Value) -> anyhow::Result<Value> {
    Artifact
        .call(ctx, json!({"action": "update", "id": id, "patch": patch}))
        .await
}

/// The refusal text of a failed call: message and hint.
fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the update must be refused"))
}

const ALPHA: &str = "docs/alpha.md";

/// Review Focus 1: a write by key to an opted-in document changes the file, seeds no id into it,
/// and names the document by `key`.
#[tokio::test]
async fn update_by_key_edits_the_file_and_names_the_key() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    for (text, status) in [("alpha", "active"), ("[[alpha]]", "fixed")] {
        let out = update(&ctx, text, json!({"status": status})).await.unwrap();
        assert_eq!(
            out,
            json!({"key": "alpha", "updated": true}),
            "{text}: {out}"
        );
        let file = std::fs::read_to_string(root.join(ALPHA)).unwrap();
        assert!(
            file.contains(&format!("status: {status}")),
            "{text}: {file}"
        );
        assert!(
            !file.contains(&id_at(&root, ALPHA)),
            "no id is seeded: {file}"
        );
    }
}

/// Review Focus 3: a worktree session's update changes the worktree's file only and leaves the
/// main checkout's file as it was.
#[tokio::test]
async fn update_in_a_worktree_session_edits_the_worktree_file_and_forks_nothing() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(project, &[]);
    let main_file = std::fs::read(main.join(ALPHA)).unwrap();

    for text in ["alpha", "[[alpha]]"] {
        let out = update(&ctx, text, json!({"title": format!("From {text}")}))
            .await
            .unwrap();
        assert_eq!(
            out,
            json!({"key": "alpha", "updated": true}),
            "{text}: {out}"
        );
    }

    let wt_file = std::fs::read_to_string(wt.join(ALPHA)).unwrap();
    assert!(wt_file.contains("title: From "), "{wt_file}");
    assert_eq!(
        std::fs::read(main.join(ALPHA)).unwrap(),
        main_file,
        "main file"
    );
}

/// R5: a body change on the derived arm records no `field_patch`: the file and git are the record,
/// so the file gains no event section.
#[tokio::test]
async fn a_body_update_writes_no_field_patch_event_on_a_derived_checkout() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);

    let ctx = derived_ctx(plain(&root), &[]);
    update(&ctx, "alpha", json!({"body": "# Alpha\n\nnew content\n"}))
        .await
        .unwrap();
    let file = std::fs::read_to_string(root.join(ALPHA)).unwrap();
    assert!(file.contains("new content"), "{file}");
    assert!(
        crate::librarian::text::event_text::parse_event_sections(&file).is_empty(),
        "no event of any kind: {file}"
    );
}

const TRACKER_REL: &str = "docs/trackers/t.md";
const TRACKER: &str = "---\nkind: tracker\ntitle: T\nstatus: active\nentry_prefix: R\n---\n\n# T\n\n## Template\n\n## R-1 — a\n\nfirst\n";

/// An entry-prefix claim in a linked worktree is checked over the index of the worktree, as in the
/// main checkout: a free prefix lands in the worktree's file, one another document holds is refused
/// naming its owner below the git root.
#[tokio::test]
async fn a_prefix_claim_in_a_worktree_is_checked_over_the_index() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) =
        linked_worktree(&[(ALPHA, alpha.as_str()), (TRACKER_REL, TRACKER)]);
    let ctx = derived_ctx(project, &[]);

    let before = std::fs::read(wt.join(ALPHA)).unwrap();
    let msg = refusal(update(&ctx, "alpha", json!({"extra": {"entry_prefix": "R"}})).await);
    assert!(
        msg.contains("already taken") && msg.contains(TRACKER_REL),
        "{msg}"
    );
    assert_eq!(std::fs::read(wt.join(ALPHA)).unwrap(), before, "file");

    update(
        &ctx,
        "alpha",
        json!({"status": "fixed", "extra": {"entry_prefix": "Q"}}),
    )
    .await
    .unwrap();
    let file = std::fs::read_to_string(wt.join(ALPHA)).unwrap();
    assert!(
        file.contains("entry_prefix: Q") && file.contains("status: fixed"),
        "{file}"
    );
    assert!(
        !std::fs::read_to_string(main.join(ALPHA))
            .unwrap()
            .contains("entry_prefix"),
        "the main file"
    );
}

/// An entry-prefix claim is checked over the documents of the index: a prefix another document
/// holds is refused naming it and leaves the file as it was; the document's own declaration, and a
/// free prefix, apply.
#[tokio::test]
async fn an_update_claiming_a_prefix_another_document_holds_is_refused_over_the_index() {
    let solo = spec_text("Solo");
    let (_tmp, root) = opted_in(&[
        (TRACKER_REL, TRACKER),
        ("docs/solo.md", solo.as_str()),
        ("docs/bare.md", solo.as_str()),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    // Another document's prefix: refused, file unchanged.
    let before = std::fs::read(root.join("docs/bare.md")).unwrap();
    let msg = refusal(update(&ctx, "bare", json!({"extra": {"entry_prefix": "R"}})).await);
    assert!(
        msg.contains("already taken") && msg.contains(TRACKER_REL),
        "{msg}"
    );
    assert_eq!(std::fs::read(root.join("docs/bare.md")).unwrap(), before);

    // The owner re-sending its own declaration is no conflict, and a free prefix applies.
    update(&ctx, "t", json!({"extra": {"entry_prefix": "R"}}))
        .await
        .unwrap();
    update(&ctx, "t", json!({"extra": {"entry_prefix": "Q"}}))
        .await
        .unwrap();
    assert!(std::fs::read_to_string(root.join(TRACKER_REL))
        .unwrap()
        .contains("entry_prefix: Q"));

    // `Q` is now the tracker's: a second claimant is refused; with `R` released, one takes it.
    let msg = refusal(update(&ctx, "bare", json!({"extra": {"entry_prefix": "Q"}})).await);
    assert!(msg.contains("already taken"), "{msg}");
    update(&ctx, "solo", json!({"extra": {"entry_prefix": "R"}}))
        .await
        .unwrap();
    assert!(std::fs::read_to_string(root.join("docs/solo.md"))
        .unwrap()
        .contains("entry_prefix: R"));
}

/// A refusal leaves the file byte-identical: the shrink guard, a shared key and a patch with both
/// body fields.
#[tokio::test]
async fn a_derived_update_that_refuses_leaves_the_file_unchanged() {
    let long = format!("{}{}", spec_text("Long"), "line of content\n".repeat(200));
    let (_tmp, root) = opted_in(&[
        ("docs/long.md", long.as_str()),
        ("docs/a/x.md", "# A\n"),
        ("docs/b/x.md", "# B\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    let files = ["docs/long.md", "docs/a/x.md", "docs/b/x.md"];
    let before: Vec<Vec<u8>> = files
        .iter()
        .map(|f| std::fs::read(root.join(f)).unwrap())
        .collect();

    let msg = refusal(update(&ctx, "long", json!({"body": "tiny"})).await);
    assert!(msg.contains("body-shrink guard"), "{msg}");
    let msg = refusal(update(&ctx, "x", json!({"status": "fixed"})).await);
    assert!(
        msg.contains("docs/a/x.md") && msg.contains("docs/b/x.md"),
        "{msg}"
    );
    let msg = refusal(update(&ctx, "long", json!({"body": "a", "body_edits": []})).await);
    assert!(msg.contains("mutually exclusive"), "{msg}");

    let after: Vec<Vec<u8>> = files
        .iter()
        .map(|f| std::fs::read(root.join(f)).unwrap())
        .collect();
    assert_eq!(after, before);
}

/// R1: a derived index that cannot be read refuses the update: the file is untouched.
#[tokio::test]
async fn a_broken_index_refuses_the_update_and_leaves_the_file_unchanged() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    let before = std::fs::read(root.join(ALPHA)).unwrap();
    break_derived_index(&root);

    for text in ["alpha", "[[alpha]]"] {
        let msg = refusal(update(&ctx, text, json!({"status": "fixed"})).await);
        assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{text}: {msg}");
    }
    assert_eq!(std::fs::read(root.join(ALPHA)).unwrap(), before);
}

/// H1: the hex id of a document the key space keeps out is refused with the one hex refusal: the
/// file stays. The id may come padded.
#[tokio::test]
async fn a_hex_id_the_index_does_not_hold_is_refused() {
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        (
            "contrib/vendor.md",
            "---\nkind: spec\nstatus: draft\n---\n\n# Vendor\n",
        ),
        (ALPHA, spec_text("Alpha").as_str()),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    let hex = id_at(&root, "contrib/vendor.md");
    let before = std::fs::read(root.join("contrib/vendor.md")).unwrap();

    let msg = refusal(
        update(
            &ctx,
            &format!("  {hex} "),
            json!({"status": "fixed", "body": "# Vendor\n\nchanged\n"}),
        )
        .await,
    );

    assert_eq!(
        msg,
        crate::librarian::tools::doc_ref::hex_refusal("id").message
    );
    assert_eq!(
        std::fs::read(root.join("contrib/vendor.md")).unwrap(),
        before,
        "the file is unchanged"
    );
}

/// E4a-R10 and the plan's constraint: no refusal of the derived arm names an absolute path or
/// `reindex`, whichever refusal it is.
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    let long = format!("{}{}", spec_text("Long"), "line of content\n".repeat(200));
    let (tmp, main, wt, project) = linked_worktree(&[
        ("docs/long.md", long.as_str()),
        ("docs/solo.md", "# Solo\n"),
        ("docs/a/x.md", "# A\n"),
        ("docs/b/x.md", "# B\n"),
    ]);
    let ctx = derived_ctx(project.clone(), &[]);
    let (main_ctx, _main_tmp) = {
        let (tmp, root) = opted_in(&[
            ("docs/solo.md", "# Solo\n"),
            ("docs/long.md", long.as_str()),
        ]);
        (derived_ctx(plain(&root), &[]), (tmp, root))
    };

    let mut texts = Vec::new();
    for (ctx, id, patch) in [
        (&ctx, "long", json!({"body": "tiny"})),
        (&ctx, "x", json!({"status": "fixed"})),
        (&ctx, "nothing-has-this", json!({"status": "fixed"})),
        (&ctx, "solo", json!({"params": {"a": 1}})),
        (&main_ctx, "solo", json!({"params": {"a": 1}})),
        (&main_ctx, "long", json!({"body": "tiny"})),
        (&main_ctx, "0123456789abcdef", json!({"status": "fixed"})),
    ] {
        texts.push(refusal(update(ctx, id, patch).await));
    }
    // A prefix another document owns: the owner is named below the git root, never by an
    // absolute path.
    let (_owner_tmp, owner_root) = opted_in(&[
        (TRACKER_REL, TRACKER),
        ("docs/bare.md", spec_text("Bare").as_str()),
    ]);
    let owner_ctx = derived_ctx(plain(&owner_root), &[]);
    let taken = refusal(update(&owner_ctx, "bare", json!({"extra": {"entry_prefix": "R"}})).await);
    assert!(
        taken.contains("already taken") && taken.contains(TRACKER_REL),
        "the refusal names the owner by its path below the git root: {taken}"
    );
    assert!(
        !taken.contains(&owner_root.display().to_string()),
        "names a path: {taken}"
    );
    texts.push(taken);
    for msg in texts {
        assert!(!msg.contains("reindex"), "{msg}");
        for path in [tmp.path(), main.as_path(), wt.as_path()] {
            assert!(
                !msg.contains(&path.display().to_string()),
                "names a path: {msg}"
            );
        }
        assert!(!msg.contains("/tmp") && !msg.contains("/dev/shm"), "{msg}");
    }
}

/// R1 (E7c-1): a write in a checkout that has not opted in is refused with the line to commit,
/// before any change: the file's bytes are as they were.
#[tokio::test]
async fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing() {
    let alpha = spec_text("Alpha");
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    crate::librarian::derived::testkit::committed_checkout(&root, &[(ALPHA, alpha.as_str())]);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .build();
    let id = id_at(&root, ALPHA);
    let file_before = std::fs::read(root.join(ALPHA)).unwrap();

    // By id through the dispatcher, and by key straight into the verb (the dispatcher leaves a
    // key to the verb, and the verb refuses it too).
    let by_id = refusal(update(&ctx, &id, json!({"status": "fixed"})).await);
    let by_key = refusal(
        super::update::call(&ctx, json!({"id": "alpha", "patch": {"status": "fixed"}})).await,
    );

    for msg in [by_id, by_key] {
        assert!(msg.contains("has not opted in"), "{msg}");
        assert!(msg.contains("/.codescout/derived.db*"), "{msg}");
        assert!(msg.contains(".gitignore"), "{msg}");
        assert!(
            !msg.contains(&root.display().to_string()),
            "names an absolute path: {msg}"
        );
    }
    assert_eq!(std::fs::read(root.join(ALPHA)).unwrap(), file_before);
}

/// A checkout whose derived catalog git ignores only through `.git/info/exclude` has not opted in
/// (the committed `.gitignore` lacks the line), although the derived index can be read there: the
/// write guard refuses it with its own text, before the resolver, which would accept it.
/// Mutation: drop `derived_checkout_for_write` from `update::call` -> the update succeeds.
#[tokio::test]
async fn a_checkout_that_ignores_the_index_only_through_info_exclude_is_refused_by_the_guard() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = crate::librarian::derived::testkit::ignored_only_by_info_exclude(&[(
        ALPHA,
        alpha.as_str(),
    )]);
    // `derived_ctx` insists on an opted-in checkout: build the context by hand.
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .build();
    let file_before = std::fs::read(root.join(ALPHA)).unwrap();

    let msg = refusal(
        super::update::call(&ctx, json!({"id": "alpha", "patch": {"status": "fixed"}})).await,
    );
    assert!(msg.contains("has not opted in"), "{msg}");

    assert_eq!(std::fs::read(root.join(ALPHA)).unwrap(), file_before);
}

/// The rule every classifier-tag test commits: documents under `docs/` get the tag `rule-tag`.
const RULES: &str = "[[rule]]\nglob = \"docs/*.md\"\nkind = \"spec\"\ntags = [\"rule-tag\"]\n";

fn tagged_text(tags: &[&str]) -> String {
    let list: String = tags.iter().map(|t| format!("- {t}\n")).collect();
    format!(
        "---\nkind: spec\ntitle: Alpha\nstatus: draft\ntags:\n{list}---\n\n# Alpha\n\ncontent\n"
    )
}

/// The tags the derived index holds for `rel` now (the rule's tag included, sorted).
fn indexed_tags(root: &Path, rel: &str) -> Vec<String> {
    let fresh = open_fresh(root).unwrap();
    query::document_at(&fresh.conn, rel).unwrap().unwrap().tags
}

fn sorted(mut tags: Vec<String>) -> Vec<String> {
    tags.sort();
    tags
}

/// A derived context with `RULES` as its classifier rules (`ctx.rules`).
fn ctx_with_rules(project: CurrentProject) -> ToolContext {
    TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: project.git_root.clone(),
        })
        .with_current_project(Arc::new(project))
        .with_rules(crate::librarian::classify::load_rules(RULES).unwrap())
        .build()
}

/// A tag a classifier rule adds is in the derived index and in no file. A derived update keeps it
/// in the index, for a body-only change and for a `tags` patch (the file's tags, then the rule's),
/// and writes it into no file.
#[tokio::test]
async fn an_update_keeps_a_classifier_rule_tag_in_the_index_and_out_of_the_file() {
    let alpha = tagged_text(&["mine"]);
    let (_tmp, root) = opted_in(&[
        (".codescout/librarian.toml", RULES),
        (ALPHA, alpha.as_str()),
    ]);
    let ctx = ctx_with_rules(plain(&root));
    assert_eq!(
        indexed_tags(&root, ALPHA),
        ["mine", "rule-tag"],
        "precondition: the index holds the rule's tag, which the file does not state"
    );

    update(&ctx, "alpha", json!({"body": "# Alpha\n\nnew content\n"}))
        .await
        .unwrap();
    assert_eq!(
        indexed_tags(&root, ALPHA),
        ["mine", "rule-tag"],
        "a body-only update keeps the rule tag"
    );

    update(&ctx, "alpha", json!({"tags": ["other"]}))
        .await
        .unwrap();
    let file = std::fs::read_to_string(root.join(ALPHA)).unwrap();
    assert!(
        file.contains("- other") && !file.contains("rule-tag"),
        "{file}"
    );
    assert_eq!(
        sorted(indexed_tags(&root, ALPHA)),
        ["other", "rule-tag"],
        "a removed tag goes, the rule's stays"
    );
}
