//! The message of a failed `semantic_search` stack query.
//!
//! The retrieval stack wraps its failures with `anyhow` context, so the error that reaches the
//! tool is a chain: the outer context names the stage (`hybrid_query`) and the inner errors name
//! the cause (`status: InvalidArgument, message: ...`). `Display` on the error prints only the
//! outer context, so a caller reads `stack search failed: hybrid_query` and learns nothing about
//! why. The message carries the whole chain.
//! Finding A-014 (`docs/issues/archive/2026-11-17-semantic-search-limit-has-no-clamp-or-refusal-and-results-carry-no-score.md`).

/// `stack search failed: <outer context>: <cause>: ...` for an error from the retrieval stack.
pub(super) fn stack_search_failed(e: &anyhow::Error) -> String {
    format!("stack search failed: {e:#}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    fn wrapped() -> anyhow::Error {
        Err::<(), _>(anyhow::anyhow!(
            "status: InvalidArgument, message: \"limit must be positive\""
        ))
        .context("hybrid_query")
        .unwrap_err()
    }

    #[test]
    fn the_message_names_the_cause_behind_the_stage() {
        let said = stack_search_failed(&wrapped());
        assert!(said.contains("hybrid_query"), "got: {said}");
        assert!(said.contains("InvalidArgument"), "got: {said}");
    }

    #[test]
    fn the_stage_comes_first_and_the_cause_after_it() {
        let said = stack_search_failed(&wrapped());
        assert_eq!(
            said,
            "stack search failed: hybrid_query: status: InvalidArgument, message: \"limit must be positive\""
        );
    }

    #[test]
    fn an_error_without_a_cause_reads_as_before() {
        let said = stack_search_failed(&anyhow::anyhow!("boom"));
        assert_eq!(said, "stack search failed: boom");
    }

    /// The five call sites in `SemanticSearch::call` must build the message with
    /// `stack_search_failed`. Plain `{e}` there prints the outer context only. This is a text
    /// scan, the only observer of the call sites: `call` builds its retrieval client from the
    /// environment, so no unit test reaches the failure path through it.
    #[test]
    fn no_call_site_formats_the_stack_error_with_plain_display() {
        let source = include_str!("semantic_search.rs");
        let plain = ["stack search failed", ": {e}"].concat();
        assert!(
            !source.contains(&plain),
            "a call site in semantic_search.rs formats the stack error with plain Display"
        );
    }
}
