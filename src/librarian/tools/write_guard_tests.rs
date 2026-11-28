//! The write guard `derived_checkout_for_write` (E7c-1, R1): a write needs a project whose checkout
//! has opted in to the derived index, and is refused otherwise, with what, why and where instead.

use std::sync::Arc;

use super::testfixture::{catalog_snapshot, derived_ctx, plain};
use super::{
    derived_checkout, derived_checkout_for_write, LibrarianRecoverableError,
    TestToolContextBuilder, ToolContext,
};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::guard::IGNORE_LINE;
use crate::librarian::derived::testkit::{committed_checkout, opted_in};

/// The message of the recoverable refusal the guard gave.
fn refusal(ctx: &ToolContext) -> String {
    let err = match derived_checkout_for_write(ctx) {
        Ok(project) => panic!("the write must be refused, got the project {project:?}"),
        Err(e) => e,
    };
    err.downcast::<LibrarianRecoverableError>()
        .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"))
        .message
}

#[test]
fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_with_the_line_to_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    committed_checkout(&root, &[("docs/plan.md", "# Plan\n")]);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .build();
    assert!(
        derived_checkout(&ctx).unwrap().is_none(),
        "precondition: the checkout has not opted in"
    );

    let msg = refusal(&ctx);

    assert!(msg.contains("has not opted in"), "what: {msg}");
    assert!(msg.contains(IGNORE_LINE), "the line to commit: {msg}");
    assert!(msg.contains("/.codescout/derived.db*"), "{msg}");
    assert!(msg.contains(".gitignore"), "{msg}");
    assert!(msg.contains("repeat the call"), "where instead: {msg}");
    assert!(!msg.contains('\n'), "one line: {msg}");
    for path in [root.as_path(), tmp.path()] {
        assert!(
            !msg.contains(&path.display().to_string()),
            "names an absolute path: {msg}"
        );
    }
}

#[test]
fn a_write_with_no_project_is_refused() {
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_derived_reads()
        .build();
    assert!(ctx.current_project.is_none());

    let msg = refusal(&ctx);

    assert!(msg.contains("no project"), "what: {msg}");
    assert!(msg.contains("workspace"), "where instead: {msg}");
    assert!(
        !msg.contains(IGNORE_LINE),
        "no project is not an opt-in problem: {msg}"
    );
    assert!(!msg.contains('\n'), "one line: {msg}");
    assert_eq!(
        msg,
        "no project is active, so there is no checkout for this `doc` write; run it in a project \
         (activate one, or pass `workspace=<repository>`; from the CLI, run inside the project, \
         or pass --project <root>), then repeat the call",
        "the write text is the one the read door shares"
    );
}

#[test]
fn an_opted_in_checkout_gives_its_project() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
    let ctx = derived_ctx(plain(&root), &[]);

    let project = derived_checkout_for_write(&ctx).unwrap();

    assert_eq!(project.git_root, root);
}

#[test]
fn a_context_that_does_not_read_the_derived_index_is_refused_with_the_line_to_commit() {
    // The MCP server and the command line build every context with `DerivedSource::Checkout`
    // (`build_tool_context_with`), so this state is a test context's. The guard asks
    // `derived_checkout`, which answers `None` for it whatever the checkout holds, and the one
    // refusal for a `None` is the "has not opted in" text: this test pins that the guard does not
    // let such a context write. It goes with `DerivedSource::Absent` (E7e).
    let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(&root)))
        .build();
    assert_eq!(ctx.derived, super::DerivedSource::Absent, "precondition");

    let msg = refusal(&ctx);

    assert!(msg.contains("has not opted in"), "{msg}");
    assert!(msg.contains(IGNORE_LINE), "{msg}");
}

#[test]
fn an_opt_in_git_cannot_read_is_refused_with_the_opt_in_refusal() {
    let (_tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
    let ctx = derived_ctx(plain(&root), &[]);
    // A repository git cannot open: the opt-in check itself errors.
    std::fs::write(
        root.join(".git/config"),
        "[core\n\trepositoryformatversion = x\n",
    )
    .unwrap();
    let opt_in_refusal = derived_checkout(&ctx)
        .expect_err("precondition: the opt-in check errors")
        .downcast::<LibrarianRecoverableError>()
        .expect("the opt-in refusal is recoverable")
        .message;

    let msg = refusal(&ctx);

    assert_eq!(msg, opt_in_refusal, "the refusal of `opted_in`, unchanged");
    assert!(
        !msg.contains(IGNORE_LINE),
        "a checkout git cannot read is not told to commit the line: {msg}"
    );
}

/// The `doc` actions that write and answer for an opt-in themselves, with the arguments that reach
/// the guard: each must be refused on a checkout that has not opted in, and each of them is also
/// listed in `DERIVED_WRITE_ACTIONS` (doc_ref.rs), which leaves its keys to the verb.
fn guarded_write_actions() -> Vec<(&'static str, serde_json::Value)> {
    use serde_json::json;
    vec![
        (
            "create",
            json!({"rel_path": "docs/new.md", "kind": "spec", "title": "New", "body": "b"}),
        ),
        (
            "update",
            json!({"id": "plan", "patch": {"status": "fixed"}}),
        ),
        ("delete", json!({"id": "plan"})),
        ("augment", json!({"id": "plan", "augment": {"prompt": "p"}})),
        (
            "append_entry",
            json!({"id": "plan", "id_prefix": "F", "title": "T", "body": "b",
                   "anchor_heading": "# Plan"}),
        ),
        (
            "event_create",
            json!({"id": "plan", "event": {"kind": "note", "payload": {"text": "x"}}}),
        ),
        (
            "link",
            json!({"src_id": "plan", "dst_id": "plan", "rel": "supersedes"}),
        ),
        (
            "rekey_prefix",
            json!({"id": "plan", "from": "T", "to": "SRI", "force": true}),
        ),
        (
            "move",
            json!({"id": "plan", "new_rel_path": "docs/moved.md"}),
        ),
    ]
}

/// `update_entry` answers every call with the params refusal, before any opt-in question; that is
/// pinned by `update_entry_is_refused_and_writes_nothing` (`params_refusal_tests.rs`), not here.
const ALWAYS_REFUSED: [&str; 1] = ["update_entry"];

/// The write actions of `doc`, by the predicate the cross-process write guard uses
/// (`librarian_call_is_write`: every advertised action but the reads), over the actions `doc`
/// accepts (`callable_actions`).
fn write_actions() -> Vec<String> {
    super::artifact::callable_actions()
        .iter()
        .filter(|action| {
            crate::librarian::adapter::librarian_call_is_write(
                "doc",
                &serde_json::json!({ "action": action }),
            )
        })
        .cloned()
        .collect()
}

/// Every write action of `doc` is in exactly one of two sets: guarded (refused on a checkout that
/// has not opted in) or always refused. A write action added to `doc` without a place in one of
/// them fails here, so it cannot write on a checkout that has not opted in
/// unseen (the failure class of bug 2026-09-02, `librarian_call_is_write`).
/// Mutation: add a name to the `action` enum of `Artifact::input_schema`.
#[test]
fn the_write_actions_of_doc_are_guarded_or_always_refused() {
    let guarded: Vec<&str> = guarded_write_actions().iter().map(|(a, _)| *a).collect();
    let mut known: Vec<&str> = guarded
        .iter()
        .chain(ALWAYS_REFUSED.iter())
        .copied()
        .collect();
    let distinct = known.len();
    known.sort_unstable();
    known.dedup();
    assert_eq!(known.len(), distinct, "a write action is in two sets");
    let mut writes = write_actions();
    writes.sort();
    assert_eq!(
        writes, known,
        "the write actions of `doc` and the actions this test places differ"
    );
    // A guarded write that names a document is one doc_ref.rs leaves to its verb: the door must not
    // resolve its key before the guard speaks (`create` names none).
    for action in &guarded {
        assert!(
            super::doc_ref::key_fields(action).is_empty()
                || super::doc_ref::DERIVED_WRITE_ACTIONS.contains(action),
            "{action}: a guarded write is left to its verb by the door"
        );
    }
}

/// On a checkout that has not opted in, and on one git ignores the index of only through
/// `.git/info/exclude`, every guarded write action of `doc` answers `has not opted in` through the
/// dispatcher, and changes nothing: not the documents, not the catalog, not `.codescout/`.
/// Mutation: take the guard out of one writer.
#[tokio::test]
async fn every_guarded_write_action_of_doc_is_refused_where_the_checkout_has_not_opted_in() {
    use crate::librarian::tools::Tool;
    let tmp = tempfile::tempdir().unwrap();
    let plain_root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    committed_checkout(&plain_root, &[("docs/plan.md", "# Plan\n")]);
    let (_tmp2, excluded_root) = crate::librarian::derived::testkit::ignored_only_by_info_exclude(
        &[("docs/plan.md", "# Plan\n")],
    );
    for (leg, root) in [("plain", &plain_root), ("info/exclude", &excluded_root)] {
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(Arc::new(plain(root)))
            .with_derived_reads()
            .build();
        assert!(
            derived_checkout(&ctx).unwrap().is_none(),
            "{leg}: precondition: the checkout has not opted in"
        );
        let before = std::fs::read(root.join("docs/plan.md")).unwrap();
        let catalog_before = catalog_snapshot(&ctx, root);
        let state_before = files_under(&root.join(".codescout"));
        for (action, mut args) in guarded_write_actions() {
            args["action"] = serde_json::json!(action);
            let err = super::artifact::Artifact
                .call(&ctx, args)
                .await
                .expect_err("a write on a checkout that has not opted in is refused");
            let msg = err
                .downcast::<LibrarianRecoverableError>()
                .unwrap_or_else(|e| panic!("{leg} {action}: a recoverable refusal, got: {e:#}"))
                .message;
            assert!(msg.contains("has not opted in"), "{leg} {action}: {msg}");
        }
        assert_eq!(
            std::fs::read(root.join("docs/plan.md")).unwrap(),
            before,
            "{leg}"
        );
        assert!(
            !root.join("docs/new.md").exists(),
            "{leg}: nothing was created"
        );
        assert_eq!(
            catalog_snapshot(&ctx, root),
            catalog_before,
            "{leg}: the catalog"
        );
        assert_eq!(
            files_under(&root.join(".codescout")),
            state_before,
            "{leg}: `.codescout/`"
        );
    }
}

/// Every file below `dir` with its bytes, in path order (empty when `dir` does not exist).
fn files_under(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                out.push((path, bytes));
            }
        }
    }
    out.sort();
    out
}

/// An argument refusal that holds for any checkout is the answer of a call on a checkout that has not
/// opted in too: the agent is not sent to commit the opt-in line to learn that its arguments are
/// wrong. The three lifecycle modes of `create` check their arguments in `parse_args`, ahead of
/// `write_project` and so of the guard. Mutation: drop the `check_box_args` call of
/// `create::parse_args`.
#[tokio::test]
async fn a_create_with_bad_arguments_on_a_checkout_that_has_not_opted_in_gets_the_argument_refusal()
{
    use crate::librarian::tools::Tool;
    use serde_json::json;
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    committed_checkout(&root, &[("docs/plan.md", "# Plan\n")]);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .build();
    assert!(derived_checkout(&ctx).unwrap().is_none(), "precondition");

    for (mode, args, says) in [
        (
            "entry",
            json!({"action": "create", "collection": "b/c", "kind": "f", "title": "T",
                   "rel_path": "x.md"}),
            "remove rel_path",
        ),
        (
            "collection",
            json!({"action": "create", "kind": "collection", "title": "T",
                   "rel_path": "docs/not-a-readme.md", "status": "open"}),
            "takes no owners, topic, time_scope, augment, status or tags",
        ),
        (
            "box",
            json!({"action": "create", "kind": "box", "title": "T", "rel_path": "b",
                   "extra": {"bogus": "x"}}),
            "a box readme takes only `summary`",
        ),
    ] {
        let err = super::artifact::Artifact
            .call(&ctx, args)
            .await
            .expect_err("a bad call is refused");
        let msg = format!("{err:#}");
        assert!(!msg.contains("has not opted in"), "{mode}: {msg}");
        assert!(msg.contains(says), "{mode}: {msg}");
    }
}

/// `graft` is not an action of `doc`: no rows exist to graft (spec: repo-relative artifact key,
/// E7c-2). `callable_actions` does not list it, and a call that names it gets the refusal every
/// unknown action gets, which names the actions `doc` accepts. Mutation: put `"graft"` back into
/// the `action` enum of `Artifact::input_schema`.
#[tokio::test]
async fn graft_is_not_a_doc_action() {
    use crate::librarian::tools::Tool;
    use serde_json::json;
    assert!(
        !super::artifact::callable_actions()
            .iter()
            .any(|a| a == "graft"),
        "`graft` is not callable"
    );
    let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
    let ctx = derived_ctx(plain(&root), &[]);

    let err = super::artifact::Artifact
        .call(&ctx, json!({"action": "graft"}))
        .await
        .expect_err("an unknown action is refused");

    let refusal = err
        .downcast::<LibrarianRecoverableError>()
        .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"));
    assert!(
        refusal
            .message
            .starts_with("unknown action 'graft' — expected one of: find, get,"),
        "{}",
        refusal.message
    );
    assert!(
        !refusal.message.contains("graft,"),
        "the list of accepted actions does not hold `graft`: {}",
        refusal.message
    );
}
