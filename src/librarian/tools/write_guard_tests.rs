//! The write guard `derived_checkout_for_write` (E7c-1, R1): a write needs a project whose checkout
//! has opted in to the derived index, and is refused otherwise, with what, why and where instead.

use std::sync::Arc;

use super::testfixture::{derived_ctx, plain};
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
