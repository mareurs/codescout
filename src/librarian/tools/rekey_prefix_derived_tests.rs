//! `doc(rekey_prefix)` as a file rewrite behind the write guard (E7c-2, R3, R4, R7): on an opted-in
//! checkout the call resolves the ledger over the derived index and moves its entry prefix in the
//! ledger's file (headings, index rows, prose self-citations, frontmatter) and in the sidecar the
//! ledger declares (`params_schema` id patterns, `prompt`). No old-catalog row is read or made, and
//! every refusal comes before the first write, in a preview as in an apply.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, LibrarianRecoverableError, Tool, ToolContext};
use crate::librarian::augmentation_sidecar as sc;
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::testkit::{committed_checkout, opted_in};
use crate::librarian::tools::testfixture::{
    assert_names_no_path, catalog_snapshot, derived_ctx, plain,
};
use crate::librarian::tools::TestToolContextBuilder;

const LEDGER: &str = "docs/trackers/ledger.md";
const OTHER: &str = "docs/trackers/other.md";
const SIDECAR: &str = "docs/augmentations/ledger.yaml";

/// The ledger: `T` entries, one of them zero-padded, a `TX` entry of another namespace, an index
/// row, and a prose self-citation in each qualified and bare form.
fn ledger_text(declared: bool) -> String {
    let declaration = if declared {
        format!("expects_augmentation: {SIDECAR}\n")
    } else {
        String::new()
    };
    format!(
        "---\nkind: tracker\ntitle: Ledger\nstatus: active\nentry_prefix: T\n\
         entry_high_water_T: 14\n{declaration}---\n\n# Ledger\n\n| ID | What |\n|---|---|\n\
         | T-001 | first |\n\n## T-001 — first\n\nSee T-14, TX-1 and ledger:T-14.\n\n\
         ## T-14 — later\n\ntail\n"
    )
}

fn other_text(body: &str) -> String {
    format!("---\nkind: tracker\ntitle: Other\nstatus: active\n---\n\n# Other\n\n{body}\n")
}

/// The sidecar the ledger declares: a schema pinning the `T` id pattern, and a prompt that teaches
/// the entry heading shape.
fn sidecar_text(pattern: &str) -> String {
    let shape = sc::AugmentationSidecar {
        schema_version: sc::SCHEMA_VERSION,
        prompt: "Each task keeps a `## T-N — <title>` section; see T-14 for the shape.".into(),
        entry_collection: Some("tasks".into()),
        params_schema: Some(json!({
            "type": "object",
            "properties": {"tasks": {"type": "array", "items": {
                "type": "object",
                "properties": {"id": {"type": "string", "pattern": pattern}}
            }}}
        })),
        render_template: None,
        append_mode: false,
        history_cap: None,
        owner: Some(LEDGER.into()),
    };
    sc::render(&shape).unwrap()
}

/// An opted-in checkout holding the ledger (declaring the sidecar when `declared`), `OTHER`, and
/// the sidecar when `sidecar` gives its text; and a context over it with an empty old catalog.
fn checkout(
    declared: bool,
    sidecar: Option<&str>,
    other: &str,
) -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    let (ledger, other) = (ledger_text(declared), other_text(other));
    let mut files = vec![(LEDGER, ledger.as_str()), (OTHER, other.as_str())];
    if let Some(text) = sidecar {
        files.push((SIDECAR, text));
    }
    let (tmp, root) = opted_in(&files);
    let ctx = derived_ctx(plain(&root), &[]);
    (tmp, root, ctx)
}

async fn rekey(ctx: &ToolContext, from: &str, to: &str, force: bool) -> anyhow::Result<Value> {
    let mut args = json!({"action": "rekey_prefix", "id": "ledger", "from": from, "to": to});
    if force {
        args["force"] = json!(true);
    }
    Artifact.call(ctx, args).await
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

/// A checkout that has not opted in: the same ledger, committed with no `.gitignore` line.
fn not_opted_in() -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    let sidecar = sidecar_text("^T-\\d+$");
    committed_checkout(
        &root,
        &[
            (LEDGER, ledger_text(true).as_str()),
            (SIDECAR, sidecar.as_str()),
        ],
    );
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .build();
    (tmp, root, ctx)
}

/// Review focus 1: in a checkout without the committed opt-in line the call is refused, in a
/// preview as in an apply, and the ledger, the sidecar and the catalog are unchanged.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_is_refused_and_nothing_changes() {
    let (_tmp, root, ctx) = not_opted_in();
    let (ledger, sidecar) = (read(&root, LEDGER), read(&root, SIDECAR));
    let snapshot = catalog_snapshot(&ctx, &root);

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(text.contains("has not opted in"), "force={force}: {text}");
    }

    assert_eq!(read(&root, LEDGER), ledger);
    assert_eq!(read(&root, SIDECAR), sidecar);
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot);
}

/// Review focus 3: a preview writes nothing and reports what the apply then does, and an Ok preview
/// is a promise that the apply succeeds. The apply makes no old-catalog row and answers with no
/// 16-hex id.
#[tokio::test]
async fn a_preview_writes_nothing_and_an_ok_preview_means_the_apply_succeeds() {
    let sidecar = sidecar_text("^T-\\d+$");
    let (_tmp, root, ctx) = checkout(true, Some(&sidecar), "No citations here.");
    let (ledger_before, sidecar_before) = (read(&root, LEDGER), read(&root, SIDECAR));
    let snapshot = catalog_snapshot(&ctx, &root);

    let preview = rekey(&ctx, "T", "SRI", false).await.unwrap();

    assert_eq!(preview["applied"], false);
    assert_eq!(preview["rel_path"], LEDGER);
    assert_eq!(preview["key"], "ledger");
    assert!(preview["hint"].as_str().unwrap().contains("force=true"));
    assert_eq!(
        read(&root, LEDGER),
        ledger_before,
        "a preview writes no ledger"
    );
    assert_eq!(
        read(&root, SIDECAR),
        sidecar_before,
        "a preview writes no sidecar"
    );
    assert_eq!(preview["moved"]["sidecar_rewritten"], true);

    let applied = rekey(&ctx, "T", "SRI", true).await.unwrap();

    assert_eq!(applied["applied"], true);
    assert_eq!(
        applied["moved"], preview["moved"],
        "the preview is the apply with its writes suppressed"
    );
    assert!(applied["next_step"].is_string());
    assert_ne!(read(&root, LEDGER), ledger_before);
    assert_ne!(read(&root, SIDECAR), sidecar_before);
    assert_eq!(
        catalog_snapshot(&ctx, &root),
        snapshot,
        "no old-catalog row is made"
    );
    for key in ["id", "artifact_id", "previous_id"] {
        assert!(
            applied.get(key).is_none(),
            "{key} names a hex id: {applied}"
        );
    }
}

/// `T-001` becomes `SRI-001` (the tail is kept as written), `T-14` becomes `SRI-14`, and the
/// other namespace `TX-1` stays. The declaration and the committed mark move with the headings,
/// and the frontmatter stays a block.
#[tokio::test]
async fn zero_padding_survives_and_another_namespace_is_untouched() {
    let (_tmp, root, ctx) = checkout(false, None, "No citations here.");

    let applied = rekey(&ctx, "T", "SRI", true).await.unwrap();

    let out = read(&root, LEDGER);
    assert!(out.contains("## SRI-001 — first"), "{out}");
    assert!(out.contains("## SRI-14 — later"), "{out}");
    assert!(out.contains("| SRI-001 | first |"), "{out}");
    assert!(
        out.contains("See SRI-14, TX-1 and ledger:SRI-14."),
        "the namespace TX is not this prefix, and the ledger's own qualified cite moves: {out}"
    );
    assert!(out.contains("entry_prefix: SRI\n"), "{out}");
    assert!(out.contains("entry_high_water_SRI: 14\n"), "{out}");
    assert!(!out.contains("T-001") && !out.contains("T-14"), "{out}");
    assert_eq!(applied["moved"]["body_lines_rewritten"], 4);
    assert_eq!(applied["moved"]["frontmatter_lines_rewritten"], 2);
    assert_eq!(applied["moved"]["sidecar_rewritten"], false);
}

/// A fenced block is the one way to mention an entry id without citing it: a four-backtick fence
/// around a three-backtick one stays whole, and the rewrite resumes after it.
#[tokio::test]
async fn fenced_text_is_not_rewritten() {
    let fenced = format!(
        "{}\n````markdown\nAn example:\n\n```\n## T-9 — not a definition\n```\n\nstill inside: T-8\n````\n\nafter: T-7\n",
        ledger_text(false)
    );
    let (tmp, root) = opted_in(&[(LEDGER, fenced.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    rekey(&ctx, "T", "SRI", true).await.unwrap();

    let out = read(&root, LEDGER);
    assert!(out.contains("## SRI-001 — first"), "{out}");
    assert!(out.contains("## T-9 — not a definition"), "{out}");
    assert!(out.contains("still inside: T-8"), "{out}");
    assert!(out.contains("after: SRI-7"), "{out}");
    drop(tmp);
}

/// An unclosed fence is refused, in a preview as in an apply: past it the rewrite cannot tell an
/// escaped token from prose. The file is unchanged.
#[tokio::test]
async fn an_unbalanced_fence_is_refused_and_writes_nothing() {
    let unbalanced = format!("{}\n```\nunclosed, and below it: T-5\n", ledger_text(false));
    let (_tmp, root) = opted_in(&[(LEDGER, unbalanced.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    let snapshot = catalog_snapshot(&ctx, &root);

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(text.contains("fence"), "force={force}: {text}");
        assert_names_no_path(&[text], &[root.as_path()]);
    }

    assert_eq!(read(&root, LEDGER), unbalanced);
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot);
}

/// Another document that cites an entry of the old prefix in the citation grammar makes the call
/// refuse and name that document, in a preview as in an apply; nothing is written. A document that
/// cites the ledger without an entry, an entry of another prefix, or the entry in a fenced example
/// does not block.
#[tokio::test]
async fn a_citer_of_the_old_prefix_in_another_document_is_refused_and_named() {
    let (_tmp, root, ctx) = checkout(false, None, "**Cites:** [[ledger:T-14]]");
    let (ledger, other) = (read(&root, LEDGER), read(&root, OTHER));
    let snapshot = catalog_snapshot(&ctx, &root);

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(
            text.contains("`docs/trackers/other.md`"),
            "names the citer by its path: {text}"
        );
        assert!(text.contains("`T`"), "names the prefix: {text}");
        assert_names_no_path(&[text], &[root.as_path()]);
    }

    assert_eq!(read(&root, LEDGER), ledger);
    assert_eq!(read(&root, OTHER), other);
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot);
}

/// A citer whose file name is no key is named by its path below the git root, directory included,
/// not by a bare file name that other directories may share.
///
/// Oracle: the refusal text. Mutation: label the citer by `document_label` and the text holds
/// `Bad_Name.md` without `docs/trackers/`.
#[tokio::test]
async fn a_citer_whose_name_is_no_key_is_named_by_its_path() {
    let ledger = ledger_text(false);
    let citer = other_text("**Cites:** [[ledger:T-14]]");
    let (_tmp, root) = opted_in(&[
        (LEDGER, ledger.as_str()),
        ("docs/trackers/Bad_Name.md", citer.as_str()),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let text = refusal(rekey(&ctx, "T", "SRI", false).await);

    assert!(text.contains("`docs/trackers/Bad_Name.md`"), "{text}");
}

/// The citer scan fails closed: a candidate that is on disk but whose text cannot be read (here
/// not UTF-8) may hold a citation, so the documents that cite the ledger are unknown and the call
/// refuses, in a preview as in an apply. The refusal names the file by its path below the git root,
/// no absolute path, and nothing is written.
///
/// Oracle: the refusal text and the bytes of the ledger and the sidecar. Mutation: skip a candidate
/// whose read fails (`let Ok(text) = door.text(..) else { continue }`) and the call returns Ok.
#[tokio::test]
async fn a_candidate_that_is_not_utf8_refuses_the_rekey_and_names_it() {
    let sidecar = sidecar_text("^T-\\d+$");
    let ledger = ledger_text(true);
    let (_tmp, root) = opted_in(&[(LEDGER, ledger.as_str()), (SIDECAR, sidecar.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    let rel = "docs/trackers/binary.md";
    std::fs::write(root.join(rel), [0xff_u8, 0xfe, b'[', b'[', b'l']).unwrap();
    let (ledger_before, sidecar_before) = (read(&root, LEDGER), read(&root, SIDECAR));
    let snapshot = catalog_snapshot(&ctx, &root);

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(text.contains(&format!("`{rel}`")), "force={force}: {text}");
        assert!(text.contains("Nothing has been written"), "{text}");
        assert_names_no_path(&[text], &[root.as_path()]);
    }

    assert_eq!(read(&root, LEDGER), ledger_before);
    assert_eq!(read(&root, SIDECAR), sidecar_before);
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot);
}

/// The scan itself: a candidate whose mode denies the read is named too, and a long list is cut
/// after five names and a count. (Through the tool, a file the process cannot open is refused
/// earlier, when the derived index reads the checkout; the scan is the second line.)
///
/// Oracle: the returned refusal. Mutation: skip a candidate whose read fails and this returns Ok.
#[cfg(unix)]
#[test]
fn the_scan_names_a_candidate_whose_mode_denies_the_read_and_caps_the_list() {
    use std::os::unix::fs::PermissionsExt;
    let ledger = ledger_text(false);
    let (_tmp, root) = opted_in(&[(LEDGER, ledger.as_str())]);
    let project = plain(&root);
    let mut locked = Vec::new();
    for n in 0..7 {
        let rel = format!("docs/trackers/locked{n}.md");
        let file = root.join(&rel);
        std::fs::write(&file, other_text("No citations here.")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        locked.push(file);
    }
    struct Restore(Vec<std::path::PathBuf>);
    impl Drop for Restore {
        fn drop(&mut self) {
            for f in &self.0 {
                let _ = std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o644));
            }
        }
    }
    let _restore = Restore(locked.clone());
    // A process that may read anyway (root) cannot make a file unreadable by its mode.
    if std::fs::read(&locked[0]).is_ok() {
        return;
    }

    let err = super::rekey_prefix::citers_of(
        std::slice::from_ref(&root),
        &project,
        LEDGER,
        "ledger",
        "T",
    )
    .expect_err("the scan must refuse");

    assert!(
        err.downcast_ref::<LibrarianRecoverableError>().is_some(),
        "a refusal is recoverable: {err:#}"
    );
    let text = format!("{err:#}");
    assert!(text.contains("`docs/trackers/locked0.md`"), "{text}");
    assert!(text.contains("`docs/trackers/locked4.md`"), "{text}");
    assert!(!text.contains("locked5"), "the list is cut: {text}");
    assert!(text.contains("and 2 more"), "{text}");
    assert!(text.contains("Nothing has been written"), "{text}");
    assert_names_no_path(&[text], &[root.as_path()]);
}

/// A candidate the read door refuses (a link out of the repository) is no document of the index,
/// and a listed file that is gone from disk holds nothing: neither blocks the call.
#[cfg(unix)]
#[tokio::test]
async fn a_link_or_a_deleted_candidate_does_not_block_the_rekey() {
    let ledger = ledger_text(false);
    let other = other_text("No citations here.");
    let (_tmp, root) = opted_in(&[
        (LEDGER, ledger.as_str()),
        (OTHER, other.as_str()),
        ("docs/trackers/gone.md", other.as_str()),
    ]);
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("target.md"), "[[ledger:T-14]]\n").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("target.md"),
        root.join("docs/trackers/escape.md"),
    )
    .unwrap();
    std::fs::remove_file(root.join("docs/trackers/gone.md")).unwrap();
    let ctx = derived_ctx(plain(&root), &[]);

    rekey(&ctx, "T", "SRI", true).await.unwrap();

    assert!(read(&root, LEDGER).contains("## SRI-14 — later"));
}

#[tokio::test]
async fn a_document_that_does_not_cite_an_old_entry_does_not_block() {
    let body = "See [[ledger]] and [[ledger:W-1]] and [[elsewhere:T-14]].\n\n\
                ```\n[[ledger:T-14]]\n```\n";
    let (_tmp, root, ctx) = checkout(false, None, body);

    rekey(&ctx, "T", "SRI", true).await.unwrap();

    assert!(read(&root, LEDGER).contains("## SRI-14 — later"));
    assert_eq!(
        read(&root, OTHER),
        other_text(body),
        "the other document is not rewritten"
    );
}

/// A document the key space keeps out (`.codescout/key-space.toml`) holds recorded evidence kept as
/// captured, so its citation of the old prefix does not block the call and is not rewritten.
#[tokio::test]
async fn a_citer_outside_the_key_space_does_not_block() {
    let ledger = ledger_text(false);
    let evidence = other_text("**Cites:** [[ledger:T-14]]");
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        (LEDGER, ledger.as_str()),
        ("contrib/evidence.md", evidence.as_str()),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    rekey(&ctx, "T", "SRI", true).await.unwrap();

    assert!(read(&root, LEDGER).contains("## SRI-14 — later"));
    assert_eq!(read(&root, "contrib/evidence.md"), evidence);
}

/// The ledger's own `[[key:T-14]]` citation is not another document's: it moves with the ledger
/// and does not block the call.
#[tokio::test]
async fn a_ledgers_own_grammar_citation_is_not_a_citer() {
    let own = ledger_text(false).replace("tail\n", "tail, and [[ledger:T-14]].\n");
    let (_tmp, root) = opted_in(&[(LEDGER, own.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    rekey(&ctx, "T", "SRI", true).await.unwrap();

    assert!(read(&root, LEDGER).contains("tail, and [[ledger:SRI-14]]."));
}

/// The ledger declares a sidecar: its `params_schema` id pattern and its `prompt` follow the
/// ledger, the rest of its shape and its owner stay, and the report says so.
#[tokio::test]
async fn a_declared_sidecar_follows_the_ledger() {
    let sidecar = sidecar_text("^T-\\d+$");
    let (_tmp, root, ctx) = checkout(true, Some(&sidecar), "No citations here.");

    let applied = rekey(&ctx, "T", "SRI", true).await.unwrap();

    let shape = sc::read(&root.join(SIDECAR)).unwrap();
    assert_eq!(
        shape.params_schema.unwrap()["properties"]["tasks"]["items"]["properties"]["id"]["pattern"],
        "^SRI-\\d+$"
    );
    assert_eq!(
        shape.prompt,
        "Each task keeps a `## SRI-N — <title>` section; see SRI-14 for the shape."
    );
    assert_eq!(shape.entry_collection.as_deref(), Some("tasks"));
    assert_eq!(shape.owner.as_deref(), Some(LEDGER));
    assert_eq!(applied["moved"]["sidecar_rewritten"], true);
    assert_eq!(applied["moved"]["schema_patterns_repointed"], 1);
    assert_eq!(applied["moved"]["prompt_rewritten"], true);
    assert!(read(&root, LEDGER).contains("## SRI-001 — first"));
}

/// A declared sidecar that is not on disk is not created: only the ledger moves.
#[tokio::test]
async fn a_declared_sidecar_that_is_absent_is_not_created() {
    let (_tmp, root, ctx) = checkout(true, None, "No citations here.");

    let applied = rekey(&ctx, "T", "SRI", true).await.unwrap();

    assert!(!root.join(SIDECAR).exists());
    assert_eq!(applied["moved"]["sidecar_rewritten"], false);
    assert!(read(&root, LEDGER).contains("## SRI-001 — first"));
}

/// R7: a schema that still holds the old prefix as an id pattern after the rewrite (here a
/// hand-rolled equivalent of `^T-\d+$` the rewrite does not recognise) is refused, naming the
/// pattern, in a preview as in an apply. Neither file is written. A pattern of another namespace
/// (`^TX-\d+$`) is not one.
#[tokio::test]
async fn a_schema_that_still_holds_the_old_prefix_is_refused() {
    let sidecar = sidecar_text("^(T)-[0-9]+$");
    let (_tmp, root, ctx) = checkout(true, Some(&sidecar), "No citations here.");
    let (ledger, sidecar_before) = (read(&root, LEDGER), read(&root, SIDECAR));

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(text.contains("^(T)-[0-9]+$"), "names the pattern: {text}");
        assert!(text.contains("params_schema"), "{text}");
        assert_names_no_path(&[text], &[root.as_path()]);
    }

    assert_eq!(read(&root, LEDGER), ledger);
    assert_eq!(read(&root, SIDECAR), sidecar_before);

    std::fs::write(root.join(SIDECAR), sidecar_text("^TX-\\d+$")).unwrap();
    rekey(&ctx, "T", "SRI", true)
        .await
        .expect("a pattern of the namespace TX is not the old prefix");
    let shape = sc::read(&root.join(SIDECAR)).unwrap();
    assert_eq!(
        shape.params_schema.unwrap()["properties"]["tasks"]["items"]["properties"]["id"]["pattern"],
        "^TX-\\d+$",
        "the pattern of another namespace is left as written"
    );
}

/// R7, the pattern the regex engine cannot compile: ECMA-only syntax (a lookahead) pins `T-` all the
/// same, so the call refuses it with the hand-fix hint instead of leaving it on the old prefix.
///
/// Oracle: the refusal text. Mutation: return false when the pattern does not compile and the
/// call is Ok.
#[tokio::test]
async fn a_schema_pattern_the_engine_cannot_compile_that_pins_the_old_prefix_is_refused() {
    let pattern = "^(?!X)T-\\d+$";
    let sidecar = sidecar_text(pattern);
    let (_tmp, root, ctx) = checkout(true, Some(&sidecar), "No citations here.");
    let (ledger, sidecar_before) = (read(&root, LEDGER), read(&root, SIDECAR));

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(text.contains(pattern), "names the pattern: {text}");
        assert!(text.contains("by hand"), "the hand-fix hint: {text}");
        assert_names_no_path(&[text], &[root.as_path()]);
    }

    assert_eq!(read(&root, LEDGER), ledger);
    assert_eq!(read(&root, SIDECAR), sidecar_before);
}

/// An Ok preview promises the apply, and the write replaces the file atomically, which needs write
/// permission on the file's directory: a writable ledger in a read-only directory is refused in the
/// preview as in the apply, naming the directory below the git root, and nothing is written.
///
/// Oracle: the refusal text and the bytes of the ledger and the sidecar. Mutation: drop the
/// directory check from `refuse_unwritable` and the preview is Ok while the apply fails.
#[cfg(unix)]
#[tokio::test]
async fn a_read_only_directory_is_refused_in_the_preview_as_in_the_apply() {
    use std::os::unix::fs::PermissionsExt;
    let sidecar = sidecar_text("^T-\\d+$");
    let (_tmp, root, ctx) = checkout(true, Some(&sidecar), "No citations here.");
    let dir = root.join("docs/trackers");
    let (ledger, sidecar_before) = (read(&root, LEDGER), read(&root, SIDECAR));
    struct Restore(std::path::PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    let _restore = Restore(dir.clone());
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    // A process that may create a file there anyway (root) cannot show the refusal.
    if std::fs::write(dir.join(".probe"), "x").is_ok() {
        let _ = std::fs::remove_file(dir.join(".probe"));
        return;
    }

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(
            text.contains("`docs/trackers`"),
            "names the directory: {text}"
        );
        assert!(text.contains("Nothing has been written"), "{text}");
        assert_names_no_path(&[text], &[root.as_path()]);
    }

    assert_eq!(read(&root, LEDGER), ledger);
    assert_eq!(read(&root, SIDECAR), sidecar_before);
}

/// A declared sidecar that is a symbolic link, or whose declared path leaves the repository, is
/// refused before anything is written, in a preview too: the file behind a link is not the
/// ledger's to rewrite.
#[cfg(unix)]
#[tokio::test]
async fn a_sidecar_that_is_a_link_is_refused_before_the_ledger_is_written() {
    let sidecar = sidecar_text("^T-\\d+$");
    let (_tmp, root, ctx) = checkout(true, Some(&sidecar), "No citations here.");
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim.yaml");
    std::fs::write(&victim, &sidecar).unwrap();
    std::fs::remove_file(root.join(SIDECAR)).unwrap();
    std::os::unix::fs::symlink(&victim, root.join(SIDECAR)).unwrap();
    let ledger = read(&root, LEDGER);

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(text.contains("symbolic link"), "names the cause: {text}");
        assert_names_no_path(&[text], &[root.as_path(), outside.path()]);
    }

    assert_eq!(std::fs::read_to_string(&victim).unwrap(), sidecar);
    assert_eq!(read(&root, LEDGER), ledger);
}

#[tokio::test]
async fn a_declared_sidecar_path_that_leaves_the_repository_is_refused() {
    let escaping = ledger_text(true).replace(SIDECAR, "../outside.yaml");
    let (_tmp, root) = opted_in(&[(LEDGER, escaping.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(text.contains("../outside.yaml"), "{text}");
        assert_names_no_path(&[text], &[root.as_path()]);
    }

    assert_eq!(read(&root, LEDGER), escaping);
}

#[tokio::test]
async fn a_sidecar_that_does_not_parse_is_refused_without_echoing_its_content() {
    let (_tmp, root, ctx) = checkout(true, Some("prompt: [unclosed\n"), "No citations here.");
    let ledger = read(&root, LEDGER);

    for force in [false, true] {
        let text = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert!(
            text.contains(SIDECAR),
            "names the sidecar by its repo path: {text}"
        );
        assert!(
            !text.contains("[unclosed"),
            "the sidecar's content is not echoed: {text}"
        );
        assert_names_no_path(&[text], &[root.as_path()]);
    }

    assert_eq!(read(&root, LEDGER), ledger);
}

/// The refusals that read only the ledger and the key space: the same prefix, a target the ledger
/// already declares, a target another ledger owns, and a target the token grammar cannot cite.
/// Each is returned before a write, in a preview too.
#[tokio::test]
async fn a_target_prefix_that_is_taken_or_not_citable_is_refused() {
    let owner =
        "---\nkind: tracker\ntitle: Owner\nstatus: active\nentry_prefix: SRX\n---\n\n# Owner\n";
    let both = ledger_text(false).replace("entry_prefix: T\n", "entry_prefix: [T, W]\n");
    let (_tmp, root) = opted_in(&[(LEDGER, both.as_str()), ("docs/trackers/owner.md", owner)]);
    let ctx = derived_ctx(plain(&root), &[]);

    for (to, expect) in [
        ("T", "same prefix"),
        ("W", "already declares"),
        ("SRX", "docs/trackers/owner.md"),
        ("DCTX", "cannot be cited"),
    ] {
        for force in [false, true] {
            let text = refusal(rekey(&ctx, "T", to, force).await);
            assert!(text.contains(expect), "to={to} force={force}: {text}");
            assert_names_no_path(&[text], &[root.as_path()]);
        }
    }

    assert_eq!(read(&root, LEDGER), both);
    rekey(&ctx, "T", "DCX", false)
        .await
        .expect("a free three-letter target previews cleanly");
}

/// A ledger that is a link to a file outside the repository is refused, in a preview as in an
/// apply: the file behind the link is not the repository's to rewrite.
#[cfg(unix)]
#[tokio::test]
async fn a_ledger_that_is_a_link_to_a_file_outside_the_repo_is_refused() {
    let (_tmp, root, ctx) = checkout(false, None, "No citations here.");
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim.md");
    let text = ledger_text(false);
    std::fs::write(&victim, &text).unwrap();
    std::fs::remove_file(root.join(LEDGER)).unwrap();
    std::os::unix::fs::symlink(&victim, root.join(LEDGER)).unwrap();

    for force in [false, true] {
        let msg = refusal(rekey(&ctx, "T", "SRI", force).await);
        assert_names_no_path(&[msg], &[root.as_path(), outside.path()]);
    }

    assert_eq!(std::fs::read_to_string(&victim).unwrap(), text);
}

/// A key the index does not hold is the resolver's refusal, and a hex id no index document has is
/// refused (E7c-1, R2): the call needs no old-catalog row and finds none.
#[tokio::test]
async fn a_document_the_index_does_not_hold_is_refused() {
    let (_tmp, root, ctx) = checkout(false, None, "No citations here.");
    let snapshot = catalog_snapshot(&ctx, &root);

    for id in ["nope", "0123456789abcdef"] {
        let err = Artifact
            .call(
                &ctx,
                json!({"action": "rekey_prefix", "id": id, "from": "T", "to": "SRI", "force": true}),
            )
            .await;
        let text = refusal(err);
        assert!(text.contains("`id`"), "{id}: {text}");
    }

    assert_eq!(catalog_snapshot(&ctx, &root), snapshot);
}
