//! `doc(move)` as a file operation behind the write guard (E7c-2, R2, R4, R5, R6): on an opted-in
//! checkout the call resolves the document over the derived index, renames its file, and rewrites
//! the `[[old-key]]` citations of the other documents and of the moved file. No old-catalog row is
//! read or made, no other byte of the file changes, and the answer names no 16-hex id.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, LibrarianRecoverableError, Tool, ToolContext};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::testkit::{committed_checkout, linked_worktree, opted_in};
use crate::librarian::preview::row::TestArtifactRowBuilder;
use crate::librarian::tools::testfixture::{assert_names_no_path, derived_ctx, plain};
use crate::librarian::tools::TestToolContextBuilder;

const PLAN: &str = "docs/trackers/plan.md";
const CITER: &str = "docs/notes/citer.md";

/// A plan whose frontmatter carries a 16-hex `id:` of the old catalog, which a move leaves alone.
const PLAN_TEXT: &str =
    "---\nid: aabbccdd11223344\nkind: tracker\ntitle: Plan\nstatus: active\n---\n\n\
                         # Plan\n\nSee [[plan:F-1]] below.\n";
const CITER_TEXT: &str = "---\nkind: note\ntitle: Citer\nstatus: active\n---\n\n\
                          See [[plan]] and [[plan:F-1|the first]], not `[[plan]]`.\n";

/// An opted-in checkout holding the plan and a document that cites it, and a context over it with
/// an empty old catalog.
fn checkout() -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    let (tmp, root) = opted_in(&[(PLAN, PLAN_TEXT), (CITER, CITER_TEXT)]);
    let ctx = derived_ctx(plain(&root), &[]);
    (tmp, root, ctx)
}

async fn mv(ctx: &ToolContext, id: &str, to: &str) -> anyhow::Result<Value> {
    Artifact
        .call(ctx, json!({"action": "move", "id": id, "new_rel_path": to}))
        .await
}

/// The refusal of a call that must be refused, as one text (message and hint), and a check that
/// it is recoverable.
fn refusal(result: anyhow::Result<Value>) -> String {
    let err = result.expect_err("the call must be refused");
    assert!(
        err.downcast_ref::<LibrarianRecoverableError>().is_some(),
        "a refusal is recoverable: {err:#}"
    );
    format!("{err:#}")
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

/// A checkout that has not opted in: the same two documents, committed with no `.gitignore` line.
fn not_opted_in() -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    committed_checkout(&root, &[(PLAN, PLAN_TEXT), (CITER, CITER_TEXT)]);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(&root)))
        .build();
    (tmp, root, ctx)
}

/// Review focus 1: in a checkout without the committed opt-in line the call is refused before any
/// change: both documents are unchanged, and the refusal names no path.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_is_refused_and_nothing_changes() {
    let (_tmp, root, ctx) = not_opted_in();
    let (plan, citer) = (read(&root, PLAN), read(&root, CITER));

    let text = refusal(mv(&ctx, "plan", "docs/archive/plan.md").await);

    assert!(text.contains("has not opted in"), "{text}");
    assert_names_no_path(&[text], &[root.as_path()]);
    assert_eq!(read(&root, PLAN), plan);
    assert_eq!(read(&root, CITER), citer);
    assert!(!root.join("docs/archive/plan.md").exists());
}

/// Review focus 2: a document with no old-catalog row moves, byte for byte (the stale `id:` of its
/// frontmatter included).
#[tokio::test]
async fn a_document_with_no_old_catalog_row_moves() {
    let (_tmp, root, ctx) = checkout();

    let out = mv(&ctx, "plan", "docs/archive/plan.md").await.unwrap();

    assert_eq!(out["moved"], true, "{out}");
    assert!(!root.join(PLAN).exists(), "the old path is gone");
    assert_eq!(
        read(&root, "docs/archive/plan.md"),
        PLAN_TEXT,
        "the moved file keeps its bytes: the key is the same, so no citation of it changes"
    );
}

/// Review focus 2: another document's `[[old-key]]` and `[[old-key:TOKEN]]` citations are
/// re-pointed on the bytes, the label stays and a code span is no citation; the answer lists what
/// it edited, as the paths to stage with the move.
#[tokio::test]
async fn a_move_rewrites_the_old_key_citations_and_reports_them() {
    let (_tmp, root, ctx) = checkout();

    let out = mv(&ctx, "plan", "docs/archive/renamed.md").await.unwrap();

    assert_eq!(
        read(&root, CITER),
        CITER_TEXT
            .replace("[[plan]] and", "[[renamed]] and")
            .replace("[[plan:F-1|", "[[renamed:F-1|"),
        "both citations take the new key, the label stays, the code span is left alone"
    );
    assert_eq!(
        read(&root, "docs/archive/renamed.md"),
        PLAN_TEXT.replace("[[plan:F-1]]", "[[renamed:F-1]]"),
        "the moved file cites its own entries by the new key and keeps every other byte"
    );
    assert_eq!(out["key_changed"], true);
    assert_eq!(out["old_key"], "plan");
    assert_eq!(out["new_key"], "renamed");
    let mut rewritten = out["key_citations_rewritten"].as_array().unwrap().clone();
    rewritten.sort_by_key(|r| r["path"].as_str().unwrap().to_string());
    assert_eq!(
        rewritten,
        [
            json!({"path": "docs/archive/renamed.md", "count": 1}),
            json!({"path": CITER, "count": 2}),
        ]
    );
    assert_eq!(out["key_citations_failed"], json!([]));
    assert!(out["key_rewrite_skipped"].is_null(), "{out}");
    let also: Vec<&str> = out["stage_also"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(
        also,
        [root.join(CITER).to_string_lossy().replace('\\', "/")],
        "the edited citer goes in the same commit; the moved file is already in `stage_together`"
    );
}

/// Review focus 2: a destination that exists is refused with the file still at the source, and the
/// occupant is untouched.
#[tokio::test]
async fn a_destination_that_exists_is_refused_and_the_file_stays() {
    let (_tmp, root, ctx) = checkout();
    let dest = "docs/archive/renamed.md";
    std::fs::create_dir_all(root.join("docs/archive")).unwrap();
    std::fs::write(root.join(dest), "already here").unwrap();

    let text = refusal(mv(&ctx, "plan", dest).await);

    assert!(
        text.contains("destination 'docs/archive/renamed.md' already exists")
            && text.contains("choose a different path or delete it first"),
        "{text}"
    );
    assert_names_no_path(&[text], &[root.as_path()]);
    assert_eq!(read(&root, PLAN), PLAN_TEXT, "the source stays in place");
    assert_eq!(
        read(&root, dest),
        "already here",
        "the occupant is untouched"
    );
    assert_eq!(read(&root, CITER), CITER_TEXT, "no citation was rewritten");
}

/// Review focus 2: the destination is free when the call checks it and a file appears there before
/// the rename. The no-clobber publish refuses with the same text, the occupant keeps its bytes, the
/// source stays, and nothing is left beside the occupant. The seam fires only inside
/// `rename_no_clobber`, so a move that publishes any other way replaces the occupant and fails here.
#[tokio::test]
async fn a_destination_that_appears_before_the_rename_is_refused() {
    let (_tmp, root, ctx) = checkout();
    let dest = root.join("docs/archive/plan.md");
    assert!(!dest.exists(), "precondition: the destination is free");

    let _planted = crate::util::fs::set_before_publish(|p| {
        std::fs::write(p, "RACER").unwrap();
    });
    let text = refusal(mv(&ctx, "plan", "docs/archive/plan.md").await);

    assert!(
        text.contains("destination 'docs/archive/plan.md' already exists")
            && text.contains("choose a different path or delete it first"),
        "{text}"
    );
    assert_eq!(
        std::fs::read(&dest).unwrap(),
        b"RACER",
        "the occupant is untouched"
    );
    assert_eq!(read(&root, PLAN), PLAN_TEXT, "the source stays in place");
    let mut left: Vec<_> = std::fs::read_dir(dest.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        ["plan.md"],
        "no staging or link residue beside the occupant"
    );
    assert_eq!(read(&root, CITER), CITER_TEXT, "no citation was rewritten");
}

const BUG: &str = "docs/issues/2026-11-27-example.md";
const BUG_ARCHIVED: &str = "docs/issues/archive/2026-11-27-example.md";

fn bug_text(status: &str, body: &str) -> String {
    format!("---\nkind: bug\ntitle: Example\nstatus: {status}\n---\n\n{body}")
}

/// A `fixed` bug that declares no fix anchor is refused on its way into `archive/` (the kind and
/// the status are the derived row's), with the file still at the source; the same bug with the
/// anchor pair moves.
#[tokio::test]
async fn a_move_into_archive_keeps_the_fix_anchor_guard() {
    let bare = bug_text("fixed", "## Summary\n\nNo pointer here.\n");
    let (_tmp, root) = opted_in(&[(BUG, bare.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    let text = refusal(mv(&ctx, "2026-11-27-example", BUG_ARCHIVED).await);

    assert!(
        text.contains("## Fix provenance"),
        "names the section: {text}"
    );
    assert!(text.contains("no_fix_commit"), "names the escape: {text}");
    assert_eq!(read(&root, BUG), bare, "the file stays put");
    assert!(
        !root.join(BUG_ARCHIVED).exists(),
        "nothing lands in archive/"
    );

    let anchored = bug_text(
        "fixed",
        "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n",
    );
    std::fs::write(root.join(BUG), &anchored).unwrap();
    mv(&ctx, "2026-11-27-example", BUG_ARCHIVED).await.unwrap();
    assert_eq!(read(&root, BUG_ARCHIVED), anchored);
}

/// R5: the answer names no 16-hex id (no field of that name, and no 16-hex-digit value anywhere in
/// it: the plan's frontmatter `id:` is one) and no field of the id repair, the graft, the vector
/// refile or the id scan; it keeps the fields the rename and the citation rewrite fill.
/// Mutation: put `"previous_id": "aabbccdd11223344"` into the answer.
#[tokio::test]
async fn a_move_response_has_no_id_fields() {
    let (_tmp, _root, ctx) = checkout();

    let out = mv(&ctx, "plan", "docs/archive/renamed.md").await.unwrap();

    let hex16 = regex::Regex::new(r"(^|[^0-9a-fA-F])[0-9a-fA-F]{16}($|[^0-9a-fA-F])").unwrap();
    assert!(
        !hex16.is_match(&out.to_string()),
        "a 16-hex value is in the answer: {out}"
    );

    for field in [
        "id",
        "previous_id",
        "id_repair_error",
        "id_changed",
        "history_grafted",
        "vectors_refiled",
        "vectors_refile_error",
        "inbound_id_citations",
        "inbound_id_citation_count",
    ] {
        assert!(out.get(field).is_none(), "{field} is in the answer: {out}");
    }
    for field in [
        "old_key",
        "new_key",
        "key_changed",
        "key_citations_rewritten",
        "key_citations_failed",
        "key_rewrite_skipped",
        "stage_also",
        "old_abs_path",
        "new_abs_path",
        "stage_together",
        "inbound_path_citations",
        "moved",
    ] {
        assert!(
            out.get(field).is_some(),
            "{field} is not in the answer: {out}"
        );
    }
}

/// E7c-1 R2 for `move`: a 16-hex id that only the old catalog holds (its row names a file outside
/// this checkout) is refused, naming the field and saying to name the document by its key, and
/// nothing changes.
#[tokio::test]
async fn a_hex_id_only_the_old_catalog_holds_is_refused() {
    let (tmp, root) = opted_in(&[(PLAN, PLAN_TEXT)]);
    let elsewhere = std::fs::canonicalize(tmp.path())
        .unwrap()
        .join("elsewhere/docs/x.md");
    let row = TestArtifactRowBuilder::new("00000000000000a1")
        .with_abs_path(elsewhere)
        .build();
    let ctx = derived_ctx(plain(&root), &[row]);

    let text = refusal(mv(&ctx, "00000000000000a1", "docs/archive/x.md").await);

    assert!(text.contains("`id`"), "names the field: {text}");
    assert!(text.contains("is a 16-hex id"), "says why: {text}");
    assert!(text.contains("key"), "says where instead: {text}");
    assert_names_no_path(&[text], &[root.as_path()]);
    assert_eq!(read(&root, PLAN), PLAN_TEXT);
}

/// R6: a session in a linked worktree moves the file of its own checkout. The main checkout's twin
/// is untouched, and the worktree's citation is rewritten in the worktree's file.
#[tokio::test]
async fn a_move_in_a_linked_worktree_changes_only_the_worktrees_file() {
    let (_tmp, main, wt, project) = linked_worktree(&[(PLAN, PLAN_TEXT), (CITER, CITER_TEXT)]);
    let ctx = derived_ctx(project, &[]);

    let out = mv(&ctx, "plan", "docs/archive/renamed.md").await.unwrap();

    assert_eq!(out["moved"], true, "{out}");
    assert!(!wt.join(PLAN).exists(), "the worktree's file moved");
    assert!(wt.join("docs/archive/renamed.md").exists());
    assert_eq!(
        read(&main, PLAN),
        PLAN_TEXT,
        "the main checkout's twin is untouched"
    );
    assert!(!main.join("docs/archive/renamed.md").exists());
    assert_eq!(
        read(&main, CITER),
        CITER_TEXT,
        "the main checkout's citer is untouched"
    );
    assert!(
        read(&wt, CITER).contains("[[renamed]]"),
        "the worktree's citer is rewritten: {}",
        read(&wt, CITER)
    );
}

/// The protected-file refusal of a move onto `.codescout/project.toml` names the destination as
/// the caller spelled it, relative to the repository, and no absolute path.
#[tokio::test]
async fn a_move_onto_a_protected_config_file_is_refused_without_an_absolute_path() {
    let (_tmp, root, ctx) = checkout();

    let err = mv(&ctx, "plan", ".codescout/project.toml")
        .await
        .expect_err("the move must be refused");
    let text = format!("{err:#}");

    assert!(text.contains("configuration file"), "the refusal: {text}");
    assert!(
        text.contains("'.codescout/project.toml'"),
        "names the destination relative to the repository: {text}"
    );
    assert_names_no_path(&[text], &[root.as_path()]);
    assert!(root.join(PLAN).exists(), "the document stays");
    assert!(!root.join(".codescout/project.toml").exists());
}

/// E4a-R10: no text names an absolute path or a temp directory: the hex-id refusals of `move`
/// and `rekey_prefix` and the by-key refusal of `move`, all over the derived index.
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    const PLAN: &str = "docs/plan.md";
    const SPEC: &str = "---\nkind: spec\ntitle: Plan\nstatus: draft\n---\n\n# Plan\n\nbody\n";

    let (tmp, root) = opted_in(&[(PLAN, SPEC)]);
    let hex = "0123456789abcdef";
    let ctx = derived_ctx(plain(&root), &[]);
    let doc = |args: Value| {
        let ctx = &ctx;
        async move { Artifact.call(ctx, args).await }
    };

    let mut texts: Vec<String> = Vec::new();
    for args in [
        json!({"action": "move", "id": hex, "new_rel_path": "docs/x.md"}),
        json!({"action": "rekey_prefix", "id": hex, "from": "T", "to": "U"}),
        json!({"action": "move", "id": "nothing-has-this", "new_rel_path": "docs/x.md"}),
    ] {
        let err = doc(args.clone()).await.expect_err("refused");
        let rec = err
            .downcast::<LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("{args}: not recoverable: {e:#}"));
        texts.push(rec.message);
        texts.extend(rec.hint);
    }
    let tmp_path = tmp.path().display().to_string();
    for text in &texts {
        for path in [root.display().to_string(), tmp_path.clone()] {
            assert!(!text.contains(&path), "names a path: {text}");
        }
        assert!(
            !text.contains("/tmp") && !text.contains("/dev/shm"),
            "{text}"
        );
    }
}
