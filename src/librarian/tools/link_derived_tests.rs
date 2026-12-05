//! `doc(link)` over the derived index (E6b Task 11: R12, R17, R26). On an opted-in checkout both
//! ends resolve over the derived index in one read; every refusal that needs no row runs first;
//! then the files (a `supersedes` link's destination status, then the relation line in the source).
//! Nothing else is written (E8-1a). No refusal names an absolute path or `reindex`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::ToolContext;
use super::{artifact::Artifact, Tool};
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::tools::testfixture::{
    assert_names_no_path, break_derived_index, derived_ctx, id_at, make_read_only, make_writable,
    mixed_umbrella, plain, BROKEN_INDEX_REFUSAL,
};

const NEW: &str = "docs/specs/new-plan.md";
const NEW_TEXT: &str = "---\nkind: spec\ntitle: New plan\nstatus: draft\n---\n\n# New plan\n";
const OLD: &str = "docs/specs/old-plan.md";
const OLD_TEXT: &str = "---\nkind: spec\ntitle: Old plan\nstatus: active\n---\n\n# Old plan\n";
const OTHER: &str = "docs/other.md";
const OTHER_TEXT: &str = "---\nkind: spec\ntitle: Other\nstatus: draft\n---\n\n# Other\n";
/// A lifecycle entry: its status is written by `doc(update)` alone.
const ENTRY: &str = "docs/boxes/bugs/bugs/2026-01-01-broken.md";
const ENTRY_KEY: &str = "2026-01-01-broken";
const ENTRY_TEXT: &str = "---\nkind: bug\ntitle: Broken\nstatus: open\n---\n\n# Broken\n";

/// `link.rs`'s refusal of a superseding link to a lifecycle entry.
const ENTRY_REMEDY: &str =
    "set the status with doc(action=\"update\") and cite the successor in the entry body";

async fn link(ctx: &ToolContext, src: &str, dst: &str, rel: &str) -> anyhow::Result<Value> {
    Artifact
        .call(
            ctx,
            json!({"action": "link", "src_id": src, "dst_id": dst, "rel": rel}),
        )
        .await
}

/// The refusal text of a failed call: message and hint.
fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the link must be refused"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// An opted-in checkout holding `files`, and a session in it.
fn derived(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(files);
    let ctx = derived_ctx(plain(&root));
    (tmp, root, ctx)
}

/// E8-1a: a link by keys between two documents writes the relation line into the source and
/// nothing else, also in an umbrella with a member that has not opted in. The answer names the
/// source by key and `rel_path`.
#[tokio::test]
async fn link_by_keys_writes_the_line() {
    let (_tmp, root, ctx) = mixed_umbrella(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);

    let out = link(&ctx, "new-plan", "[[old-plan]]", "implements")
        .await
        .unwrap();

    assert_eq!(
        out,
        json!({"status": "ok", "key": "new-plan", "rel_path": NEW}),
        "{out}"
    );
    assert_eq!(
        read(&root.join(NEW)),
        format!("{NEW_TEXT}\n## Relations\n\n**Implements:** [[old-plan]]\n")
    );
    assert_eq!(
        read(&root.join(OLD)),
        OLD_TEXT,
        "a plain link writes no dst"
    );
}

/// E8-1a: a `supersedes` link writes the destination's `status: superseded` into its file and the
/// relation line into the source, and nothing else, also in an umbrella with a member that has not
/// opted in. The answer names the destination, with the previous status from the index; the key
/// addresses it, so no `id`.
#[tokio::test]
async fn a_supersedes_link_writes_both_files_and_names_the_destination_by_key() {
    let (_tmp, root, ctx) =
        mixed_umbrella(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT), (OTHER, OTHER_TEXT)]);

    let out = link(&ctx, "new-plan", "old-plan", "supersedes")
        .await
        .unwrap();

    assert_eq!(
        out,
        json!({
            "ok": true,
            "superseded": {"key": "old-plan", "rel_path": OLD, "status": "superseded",
                           "previous_status": "active"},
            "text_twin": "written",
            "key": "old-plan",
            "rel_path": OLD,
        }),
        "{out}"
    );
    let dst_text = read(&root.join(OLD));
    assert!(dst_text.contains("status: superseded"), "{dst_text}");
    assert!(read(&root.join(NEW)).ends_with("## Relations\n\n**Supersedes:** [[old-plan]]\n"));
    assert_eq!(read(&root.join(OTHER)), OTHER_TEXT);
}

/// The previous status a `supersedes` answer gives is the one the destination's file held, not a
/// default: a file that says `draft` answers `draft`.
#[tokio::test]
async fn a_supersedes_answer_gives_the_status_the_destination_file_held() {
    let old = OLD_TEXT.replace("status: active", "status: draft");
    assert_ne!(
        old, OLD_TEXT,
        "the fixture must hold `status: active` to change"
    );
    let (_tmp, root, ctx) = mixed_umbrella(&[(NEW, NEW_TEXT), (OLD, &old)]);

    let out = link(&ctx, "new-plan", "old-plan", "supersedes")
        .await
        .unwrap();

    assert_eq!(out["superseded"]["previous_status"], "draft", "{out}");
    assert!(read(&root.join(OLD)).contains("status: superseded"));
}

/// R3, R19, I-1: a link in a linked worktree writes the worktree's files; the main checkout's files
/// stay byte-identical.
#[tokio::test]
async fn a_link_in_a_worktree_writes_the_worktree_files_and_leaves_the_main_files_byte_identical() {
    let (_tmp, main, wt, project) = linked_worktree(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    let ctx = derived_ctx(project);
    let main_files: Vec<Vec<u8>> = [NEW, OLD]
        .iter()
        .map(|rel| std::fs::read(main.join(rel)).unwrap())
        .collect();

    let out = link(&ctx, "new-plan", "old-plan", "supersedes")
        .await
        .unwrap();

    assert_eq!(out["text_twin"], json!("written"), "{out}");
    assert!(read(&wt.join(NEW)).contains("**Supersedes:** [[old-plan]]"));
    assert!(read(&wt.join(OLD)).contains("status: superseded"));
    let main_after: Vec<Vec<u8>> = [NEW, OLD]
        .iter()
        .map(|rel| std::fs::read(main.join(rel)).unwrap())
        .collect();
    assert_eq!(main_after, main_files, "the main checkout's files");
}

/// E7b-1 R5: a rel that gives no label cannot be written as a relation line, so the link is
/// refused and records nothing.
#[tokio::test]
async fn a_link_whose_rel_is_not_a_label_is_refused() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "new-plan", "old-plan", "depends2").await);

    assert!(
        msg.contains(&format!("`{NEW}` is not written")) && msg.contains("rel is not a label: "),
        "{msg}"
    );
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);
}

const LEDGER: &str = "docs/ledger.md";
const LEDGER_TEXT: &str = "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n";
const INDEX: &str = "docs/index.md";
const INDEX_TEXT: &str = "---\nkind: collection\n---\n\n# Index\n";

/// E7b-1 R5: a ledger or a collection index holds many records, so a relation line in it names no
/// one subject: the link from it is refused with the reason, and nothing is written.
#[tokio::test]
async fn a_link_from_a_ledger_is_refused_and_writes_nothing() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, LEDGER_TEXT), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "ledger", "old-plan", "implements").await);

    assert!(
        msg.contains(&format!("`{LEDGER}` is not written")) && msg.contains("a ledger"),
        "{msg}"
    );
    assert_eq!(read(&root.join(LEDGER)), LEDGER_TEXT, "the source bytes");
    assert_eq!(read(&root.join(OLD)), OLD_TEXT);
    assert_names_no_path(&[msg], &[&root]);
}

#[tokio::test]
async fn a_link_from_a_collection_index_is_refused() {
    let (_tmp, root, ctx) = derived(&[(INDEX, INDEX_TEXT), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "index", "old-plan", "implements").await);

    assert!(msg.contains("a collection index"), "{msg}");
    assert_eq!(read(&root.join(INDEX)), INDEX_TEXT);
}

/// A source whose frontmatter does not parse cannot be judged a home, so the link is refused as a
/// recoverable refusal that names the source and the fix, and nothing is written.
#[tokio::test]
async fn a_link_from_a_document_whose_frontmatter_does_not_parse_is_refused_recoverably() {
    const BROKEN: &str = "docs/broken.md";
    const BROKEN_TEXT: &str = "---\nsingle_writer: [true\n---\n\n# Broken\n";
    let (_tmp, root, ctx) = derived(&[(BROKEN, BROKEN_TEXT), (OLD, OLD_TEXT)]);

    let err = link(&ctx, "broken", "old-plan", "implements")
        .await
        .expect_err("refused");

    assert!(
        err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .is_some(),
        "{err:#}"
    );
    let msg = format!("{err:#}");
    assert!(
        msg.contains("doc(link)") && msg.contains(&format!("`{BROKEN}` is not written")),
        "{msg}"
    );
    assert!(
        msg.contains("frontmatter does not parse") && msg.contains("fix the frontmatter of"),
        "{msg}"
    );
    assert_eq!(read(&root.join(BROKEN)), BROKEN_TEXT);
}

/// E7b-1 R5: only the source is judged; a link to a ledger names the ledger by key in the line of
/// a plain source.
#[tokio::test]
async fn a_link_to_a_ledger_is_written() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (LEDGER, LEDGER_TEXT)]);

    let out = link(&ctx, "new-plan", "ledger", "implements")
        .await
        .unwrap();

    assert_eq!(out["status"], json!("ok"), "{out}");
    assert_eq!(
        read(&root.join(NEW)),
        format!("{NEW_TEXT}\n## Relations\n\n**Implements:** [[ledger]]\n")
    );
    assert_eq!(read(&root.join(LEDGER)), LEDGER_TEXT);
}

/// Review Focus 4: a superseding link from a ledger is refused before the destination's status
/// write, so the destination file keeps its status.
#[tokio::test]
async fn a_superseding_link_from_a_ledger_leaves_the_destination_status() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, LEDGER_TEXT), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "ledger", "old-plan", "supersedes").await);

    assert!(msg.contains("a ledger"), "{msg}");
    assert_eq!(read(&root.join(OLD)), OLD_TEXT, "the destination's status");
    assert_eq!(read(&root.join(LEDGER)), LEDGER_TEXT);
}

/// Review Focus 5: the shared check runs first, so a ledger that already holds the identical line
/// is refused, not skipped as `already present`.
#[tokio::test]
async fn a_link_from_a_ledger_with_the_line_present_is_refused() {
    let with_line = format!("{LEDGER_TEXT}\n## Relations\n\n**Implements:** [[old-plan]]\n");
    let (_tmp, root, ctx) = derived(&[(LEDGER, &with_line), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "ledger", "old-plan", "implements").await);

    assert!(msg.contains("a ledger"), "{msg}");
    assert!(!msg.contains("already present"), "{msg}");
    assert_eq!(read(&root.join(LEDGER)), with_line);
}

/// Review Focus 3: in a linked worktree the file judged is the worktree's copy (the file the write
/// lands on), and a refusal forks nothing: the worktree's copy of the source is a ledger, and no
/// file byte changes.
#[tokio::test]
async fn a_refused_link_in_a_linked_worktree_forks_nothing() {
    let (_tmp, main, wt, project) = linked_worktree(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    let ctx = derived_ctx(project);
    let ledger_copy = "---\nkind: tracker\nentry_prefix: F\n---\n\n# New plan\n";
    std::fs::write(wt.join(NEW), ledger_copy).unwrap();

    let msg = refusal(link(&ctx, "new-plan", "old-plan", "supersedes").await);

    assert!(msg.contains("a ledger"), "{msg}");
    assert_eq!(read(&wt.join(NEW)), ledger_copy);
    assert_eq!(read(&wt.join(OLD)), OLD_TEXT, "the destination's status");
    assert_eq!(read(&main.join(NEW)), NEW_TEXT);
}

/// The control: the main checkout's copy is a ledger but the worktree's copy, which the write
/// lands on, is plain: the link is written there.
#[tokio::test]
async fn a_link_in_a_linked_worktree_whose_main_copy_is_a_ledger_is_written() {
    let (_tmp, main, wt, project) = linked_worktree(&[(NEW, LEDGER_TEXT), (OLD, OLD_TEXT)]);
    let ctx = derived_ctx(project);
    std::fs::write(wt.join(NEW), NEW_TEXT).unwrap();

    let out = link(&ctx, "new-plan", "old-plan", "implements")
        .await
        .unwrap();

    assert_eq!(out["status"], json!("ok"), "{out}");
    assert!(read(&wt.join(NEW)).contains("**Implements:** [[old-plan]]"));
    assert_eq!(read(&main.join(NEW)), LEDGER_TEXT);
}

/// I-8: a `supersedes` link to a lifecycle entry is refused with `link.rs`'s words before anything
/// is written (judged by its path): in the main checkout, and in a worktree.
#[tokio::test]
async fn a_supersedes_link_to_an_entry_is_refused() {
    let refused = |msg: &str| {
        assert!(
            msg.contains("an entry's status is written by doc(action=\"update\")")
                && msg.contains(ENTRY_REMEDY),
            "{msg}"
        );
    };

    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (ENTRY, ENTRY_TEXT)]);
    refused(&refusal(
        link(&ctx, "new-plan", ENTRY_KEY, "supersedes").await,
    ));
    assert_eq!(read(&root.join(ENTRY)), ENTRY_TEXT);
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);

    let (_wtmp, main, wt, project) = linked_worktree(&[(NEW, NEW_TEXT), (ENTRY, ENTRY_TEXT)]);
    let wctx = derived_ctx(project);
    refused(&refusal(
        link(&wctx, "new-plan", ENTRY_KEY, "supersedes").await,
    ));
    for root in [&main, &wt] {
        assert_eq!(read(&root.join(ENTRY)), ENTRY_TEXT);
        assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    }
}

/// M-12, R1: a broken index refuses the link and nothing is written.
#[tokio::test]
async fn a_broken_index_refuses_and_writes_nothing() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    break_derived_index(&root);

    for rel in ["implements", "supersedes"] {
        let msg = refusal(link(&ctx, "new-plan", "old-plan", rel).await);
        assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{rel}: {msg}");
    }
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    assert_eq!(read(&root.join(OLD)), OLD_TEXT);
}

/// E4a-R10: no refusal names an absolute path or `reindex`.
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    const FENCED: &str = "docs/fenced.md";
    let (tmp, root, ctx) = derived(&[
        (NEW, NEW_TEXT),
        (OLD, OLD_TEXT),
        (ENTRY, ENTRY_TEXT),
        (FENCED, "---\nkind: spec\n---\n\n# F\n\n```\nunclosed\n"),
        ("docs/x/dup.md", "# X\n"),
        ("docs/y/dup.md", "# Y\n"),
    ]);
    let mut texts = Vec::new();
    for (src, dst, rel) in [
        ("nothing-has-this-key", "old-plan", "implements"),
        ("new-plan", "nothing-has-this-key", "implements"),
        ("dup", "old-plan", "implements"),
        ("new-plan", ENTRY_KEY, "supersedes"),
        ("new-plan", "0123456789abcdef", "implements"),
        ("fenced", "old-plan", "implements"),
        ("fenced", "old-plan", "supersedes"),
    ] {
        texts.push(refusal(link(&ctx, src, dst, rel).await));
    }
    assert_eq!(
        read(&root.join(OLD)),
        OLD_TEXT,
        "the fenced source refused first"
    );
    // A file write that fails: the relation line, and the destination's status.
    for (path, rel) in [
        (root.join(NEW), "implements"),
        (root.join(OLD), "supersedes"),
    ] {
        // A user a read-only file does not bind (root) cannot set this case up; it is skipped.
        if make_read_only(&path) {
            let msg = refusal(link(&ctx, "new-plan", "old-plan", rel).await);
            texts.push(msg);
            make_writable(&path);
        }
    }
    // A broken index.
    break_derived_index(&root);
    texts.push(refusal(
        link(&ctx, "new-plan", "old-plan", "implements").await,
    ));

    assert!(texts.len() >= 8, "{texts:#?}");
    assert_names_no_path(&texts, &[tmp.path(), &root]);
}

/// A document inside the checkout that the key space keeps out of the derived index: its hex id is
/// refused (R2).
const VENDOR: &str = "contrib/vendor.md";
const VENDOR_TEXT: &str = "---\nkind: spec\ntitle: Vendor\nstatus: active\n---\n\n# Vendor\n";
const KEY_SPACE: (&str, &str) = (".codescout/key-space.toml", "exclude = [\"contrib\"]\n");

/// H1: a source named by the hex id of a file the key space keeps out is refused with the one hex
/// refusal: no line is written.
#[tokio::test]
async fn a_source_the_key_space_keeps_out_is_refused() {
    let (_tmp, root, ctx) = derived(&[KEY_SPACE, (VENDOR, VENDOR_TEXT), (OLD, OLD_TEXT)]);
    let vendor = id_at(&root, VENDOR);

    let msg = refusal(link(&ctx, &vendor, "old-plan", "implements").await);

    assert_eq!(
        msg,
        crate::librarian::tools::doc_ref::hex_refusal("src_id").message
    );
    assert_eq!(read(&root.join(VENDOR)), VENDOR_TEXT, "no line written");
    assert_eq!(read(&root.join(OLD)), OLD_TEXT);
}

/// H1: a link, plain or superseding, whose destination is named by a hex id is refused with the
/// one hex refusal: neither file is written, so the destination keeps its status.
#[tokio::test]
async fn a_link_to_a_destination_the_key_space_keeps_out_is_refused() {
    let (_tmp, root, ctx) = derived(&[KEY_SPACE, (VENDOR, VENDOR_TEXT), (NEW, NEW_TEXT)]);
    let vendor = id_at(&root, VENDOR);

    for rel in ["implements", "supersedes"] {
        let msg = refusal(link(&ctx, "new-plan", &vendor, rel).await);

        assert_eq!(
            msg,
            crate::librarian::tools::doc_ref::hex_refusal("dst_id").message,
            "{rel}"
        );
        assert_eq!(
            read(&root.join(VENDOR)),
            VENDOR_TEXT,
            "{rel}: the destination is not written"
        );
        assert_eq!(
            read(&root.join(NEW)),
            NEW_TEXT,
            "{rel}: the source is not written"
        );
    }
}

/// A context over `root` that reads its derived index. [`derived_ctx`] insists on an opted-in
/// checkout; the guard tests below need one that has not opted in.
fn ctx_at(root: &Path) -> ToolContext {
    super::TestToolContextBuilder::new()
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(std::sync::Arc::new(plain(root)))
        .build()
}

/// Every refusal of `messages` is the write guard's: its own text, the line to commit and the file
/// that takes it, and no absolute path.
fn assert_guard_refusals(messages: &[String], root: &Path) {
    assert!(!messages.is_empty());
    for msg in messages {
        assert!(msg.contains("has not opted in"), "{msg}");
        assert!(msg.contains("/.codescout/derived.db*"), "{msg}");
        assert!(msg.contains(".gitignore"), "{msg}");
        assert!(
            !msg.contains(&root.display().to_string()),
            "names an absolute path: {msg}"
        );
    }
}

/// R1 (E7c-1): a link in a checkout that has not opted in is refused with the line to commit,
/// before any change, whichever way the call names the documents and whatever rel it asks (a plain
/// one, a `supersedes`): the files' bytes are as they were.
#[tokio::test]
async fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    crate::librarian::derived::testkit::committed_checkout(
        &root,
        &[(NEW, NEW_TEXT), (OLD, OLD_TEXT), (OTHER, OTHER_TEXT)],
    );
    let ctx = ctx_at(&root);
    let (new, old, other) = (id_at(&root, NEW), id_at(&root, OLD), id_at(&root, OTHER));
    let files_before = [NEW, OLD, OTHER].map(|rel| std::fs::read(root.join(rel)).unwrap());

    let mut messages = Vec::new();
    for (src, dst, rel) in [
        (&new, &other, "implements"),
        (&new, &old, "supersedes"),
        (&new, &old, "Supersedes"),
    ] {
        messages.push(refusal(link(&ctx, src, dst, rel).await));
    }
    // By key and by `[[key]]`, into the verb, past the door.
    for (src, dst, rel) in [
        ("new-plan", "other", "implements"),
        ("[[new-plan]]", "[[old-plan]]", "supersedes"),
    ] {
        messages.push(refusal(
            super::link::call(&ctx, json!({"src_id": src, "dst_id": dst, "rel": rel})).await,
        ));
    }
    assert_guard_refusals(&messages, &root);

    let files_after = [NEW, OLD, OTHER].map(|rel| std::fs::read(root.join(rel)).unwrap());
    assert_eq!(files_after, files_before);
}

/// A checkout whose derived catalog git ignores only through `.git/info/exclude` has not opted in
/// (the committed `.gitignore` lacks the line), although the derived index can be read there: the
/// write guard refuses it with its own text, before the resolver, which would accept it.
/// Mutation: replace `derived_checkout_for_write(ctx)?` in `link::call` by `ctx.current_project`
/// -> the link is recorded.
#[tokio::test]
async fn a_checkout_that_ignores_the_index_only_through_info_exclude_is_refused_by_the_guard() {
    let (_tmp, root) = crate::librarian::derived::testkit::ignored_only_by_info_exclude(&[
        (NEW, NEW_TEXT),
        (OLD, OLD_TEXT),
    ]);
    let ctx = ctx_at(&root);
    let files_before = [NEW, OLD].map(|rel| std::fs::read(root.join(rel)).unwrap());

    let mut messages = Vec::new();
    for rel in ["implements", "supersedes"] {
        messages.push(refusal(
            super::link::call(
                &ctx,
                json!({"src_id": "new-plan", "dst_id": "old-plan", "rel": rel}),
            )
            .await,
        ));
    }
    assert_guard_refusals(&messages, &root);

    let files_after = [NEW, OLD].map(|rel| std::fs::read(root.join(rel)).unwrap());
    assert_eq!(files_after, files_before);
}

/// R1 (E7c-1): a call with no project is refused with its own text, before any change.
#[tokio::test]
async fn a_write_with_no_project_is_refused() {
    let ctx = super::TestToolContextBuilder::new().build();

    let msg = refusal(
        super::link::call(
            &ctx,
            json!({"src_id": "new-plan", "dst_id": "old-plan", "rel": "implements"}),
        )
        .await,
    );

    assert!(msg.contains("no project is active"), "{msg}");
}

// ---- the behaviours every link shares: spellings, repeats, failed writes, unwritable sources ----

/// A `supersedes` link in any spelling the label reader accepts is the same fact: the destination's
/// frontmatter moves to `superseded` and the source gets the same relation line.
// mutation: `superseding` compares `a.rel == "supersedes"` (the exact spelling).
#[tokio::test]
async fn a_supersedes_rel_in_any_spelling_marks_the_destination_superseded() {
    for spelling in ["Supersedes", "SUPERSEDES"] {
        let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);

        link(&ctx, "new-plan", "old-plan", spelling).await.unwrap();

        let dst = read(&root.join(OLD));
        assert!(
            dst.contains("status: superseded"),
            "{spelling}: the destination says superseded; got:\n{dst}"
        );
        assert!(
            read(&root.join(NEW)).ends_with("## Relations\n\n**Supersedes:** [[old-plan]]\n"),
            "{spelling}: the source's line"
        );
    }
}

/// The same link twice leaves one line, the second call saying why it wrote nothing;
/// a second relation joins the one `## Relations` section.
#[tokio::test]
async fn a_repeated_link_writes_nothing_and_a_second_relation_joins_the_one_section() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    link(&ctx, "new-plan", "old-plan", "implements")
        .await
        .unwrap();
    let after_first = read(&root.join(NEW));

    let second = link(&ctx, "new-plan", "old-plan", "implements")
        .await
        .unwrap();

    assert_eq!(
        second,
        json!({"ok": true, "text_twin": "skipped: already present",
               "key": "new-plan", "rel_path": NEW}),
        "{second}"
    );
    assert_eq!(
        read(&root.join(NEW)),
        after_first,
        "the second call writes nothing"
    );
    assert_eq!(
        after_first.matches("**Implements:** [[old-plan]]").count(),
        1
    );
    assert_eq!(after_first.matches("## Relations").count(), 1);

    link(&ctx, "new-plan", "old-plan", "rests_on")
        .await
        .unwrap();

    let text = read(&root.join(NEW));
    assert!(
        text.ends_with("**Implements:** [[old-plan]]\n\n**Rests on:** [[old-plan]]\n"),
        "{text}"
    );
    assert_eq!(text.matches("## Relations").count(), 1, "{text}");
}

/// The source's file cannot be written: the I/O error of the write door reaches the caller by the
/// document's `rel_path` and the source keeps its bytes. A `supersedes` link has already changed its
/// destination by then, and the error says so.
#[cfg(unix)]
#[tokio::test]
async fn a_failed_file_write_is_an_error() {
    let (tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    // A user a read-only file does not bind (root) cannot set this case up.
    if !make_read_only(&root.join(NEW)) {
        return;
    }

    let plain_err = refusal(link(&ctx, "new-plan", "old-plan", "implements").await);
    let superseding = refusal(link(&ctx, "new-plan", "old-plan", "supersedes").await);
    make_writable(&root.join(NEW));

    for msg in [&plain_err, &superseding] {
        assert!(
            msg.contains(&format!(
                "doc(link): cannot write `{NEW}`, so no link was recorded"
            )),
            "{msg}"
        );
        assert!(msg.contains("Permission denied"), "{msg}");
        assert!(!msg.contains("partly written"), "{msg}");
    }
    assert!(
        !plain_err.contains("was already changed"),
        "a plain link changes no destination: {plain_err}"
    );
    assert!(
        superseding.contains(&format!(
            "`{OLD}` was already changed to `status: superseded`"
        )),
        "{superseding}"
    );
    assert_names_no_path(&[plain_err, superseding], &[tmp.path(), &root]);
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    assert!(read(&root.join(OLD)).contains("status: superseded"));
}

/// An unclosed code fence swallows the new line: it would not read back, so the link is refused
/// with nothing recorded. A `supersedes` link checks that the source can take the line BEFORE it
/// writes the destination, so the destination keeps its bytes and the error claims no change.
#[tokio::test]
async fn a_source_that_cannot_take_the_line_leaves_the_destination_alone() {
    let fenced = format!("{NEW_TEXT}\n```\nunclosed\n");
    let (_tmp, root, ctx) = derived(&[(NEW, &fenced), (OLD, OLD_TEXT)]);

    for rel in ["implements", "supersedes"] {
        let msg = refusal(link(&ctx, "new-plan", "old-plan", rel).await);

        assert!(msg.contains("nothing was added"), "{rel}: {msg}");
        assert!(msg.contains("no link was recorded"), "{rel}: {msg}");
        assert!(!msg.contains("already changed"), "{rel}: {msg}");
        assert_names_no_path(&[msg], &[&root]);
    }
    assert_eq!(read(&root.join(NEW)), fenced);
    assert_eq!(
        read(&root.join(OLD)),
        OLD_TEXT,
        "the destination is byte-identical"
    );
}

/// A document the working tree has deleted is refused, as the source and as the destination: no
/// line, no destination status.
#[tokio::test]
async fn a_document_the_working_tree_deleted_is_refused_and_nothing_is_written() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    std::fs::remove_file(root.join(NEW)).unwrap();

    let as_source = refusal(link(&ctx, "new-plan", "old-plan", "supersedes").await);
    let as_destination = refusal(link(&ctx, "old-plan", "new-plan", "supersedes").await);

    assert!(
        as_source.starts_with("`src_id`: ") && as_source.contains("deleted"),
        "{as_source}"
    );
    assert!(
        as_destination.starts_with("`dst_id`: ") && as_destination.contains("deleted"),
        "{as_destination}"
    );
    assert_eq!(
        read(&root.join(OLD)),
        OLD_TEXT,
        "the destination is byte-identical"
    );
}

/// The real plan stays AFTER the destination write: here the source and the destination are one
/// file, so a plan made once before that write would build its bytes from the text without the new
/// status, and writing them would put `status: active` back.
#[tokio::test]
async fn a_self_supersedes_keeps_both_the_new_status_and_the_line() {
    let (_tmp, root, ctx) = derived(&[(OLD, OLD_TEXT)]);

    let out = link(&ctx, "old-plan", "old-plan", "supersedes")
        .await
        .unwrap();

    assert_eq!(out["text_twin"], json!("written"), "{out}");
    let text = read(&root.join(OLD));
    assert!(text.contains("status: superseded"), "{text}");
    assert!(!text.contains("status: active"), "{text}");
    assert!(
        text.ends_with("## Relations\n\n**Supersedes:** [[old-plan]]\n"),
        "{text}"
    );
}

/// A document the main checkout holds and the worktree has no file for is not a document of the
/// worktree's index: a link to or from it is refused, by key and by the main checkout's hex id, and
/// forks nothing (no file in the worktree), for a plain and a `supersedes` link alike.
#[tokio::test]
async fn a_link_to_or_from_a_document_only_the_main_checkout_has_is_refused_and_forks_nothing() {
    let (_tmp, main, wt, project) = linked_worktree(&[(NEW, NEW_TEXT)]);
    std::fs::write(main.join(OLD), OLD_TEXT).unwrap();
    let main_id = id_at(&main, OLD);
    let ctx = derived_ctx(project);

    for rel in ["implements", "supersedes"] {
        for (src, dst, field) in [
            ("new-plan", "old-plan", "`dst_id`"),
            ("new-plan", main_id.as_str(), "`dst_id`"),
            ("old-plan", "new-plan", "`src_id`"),
            (main_id.as_str(), "new-plan", "`src_id`"),
        ] {
            let msg = refusal(link(&ctx, src, dst, rel).await);
            assert!(msg.starts_with(field), "{rel} {src} {dst}: {msg}");
        }
    }

    assert!(!wt.join(OLD).exists(), "no file in the worktree");
    assert_eq!(read(&wt.join(NEW)), NEW_TEXT);
    assert_eq!(read(&main.join(OLD)), OLD_TEXT);
}
