//! Why a tool answered with a `completeness_warning` — record-only.
//!
//! A warned answer reads `success` in `usage.db`: the warning lives in the delivered text,
//! which `OutputForm::Text` tools (`symbols`, `references`, ...) send as compact text, so
//! `result_facts` cannot read the JSON key. Without this sink a reader of the database cannot
//! split the warned zeros by cause, and cannot tell whether a fix lowered one of them.
//!
//! A value names the CAUSE the tool attached to its warning. It says nothing about whether the
//! answer was wrong, and nothing reads it back into behavior.
//!
//! The channel is a task-local rather than a `ToolContext` field for the reason
//! `observed::OBSERVED_SINK` records: `ToolContext` is built by bare struct literal at well
//! over a hundred sites. Like that sink it holds only while no `tokio::spawn` separates
//! `UsageRecorder::record_content` from the tool body; a spawn there would make [`record`] a
//! silent no-op and every row NULL.

use std::cell::RefCell;

/// The cause a tool gave for a warned answer. NULL in the column means the answer carried no
/// warning, or its tool does not record a cause yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    /// No language server is configured for the language of the files searched. Permanent.
    NoServer,
    /// A server exists but did not answer for the files searched: it failed to start, failed to
    /// read the file, or gave no symbols. A retry may help.
    ServerFailed,
    /// The project walk could not see part of the tree, or accepted no file at all.
    WalkIncomplete,
    /// The search ran out of its budget and returned a partial result.
    SearchCut,
    /// `references` got no location at all from the server, not even the symbol's own
    /// declaration: the reference index is not ready (a cold or reloading server).
    IndexCold,
    /// `references` got no location outside the definition file, but a text scan finds the
    /// symbol's name in other source files. Either the index is incomplete or those hits are
    /// not uses; nothing checked which.
    LspSparse,
    /// `references` got no location outside the definition file, and the text-scan
    /// cross-check did not cover the whole project, so the zero is unconfirmed.
    ScanIncomplete,
    /// The call-hierarchy cross-check found more call sites than `references` found
    /// references. Call sites are a subset of references, so the reference set is incomplete.
    CallSitesExceedRefs,
    /// `call_graph` could not analyze one or more hops (a timeout, a server failure), so the
    /// graph may lack edges in those scopes.
    HopsUnanalyzed,
    /// A `glob` admitted no file under the searched root, so nothing was opened: the zero is
    /// about the file filter, not the pattern.
    GlobStarved,
    /// Every file the filter admitted was skipped as binary, so nothing was read.
    BinaryOnly,
    /// Hidden paths were not searched or listed (`include_hidden` is off) and the answer says so.
    HiddenSkipped,
    /// `include_hidden` lifted the dotfile filter but gitignore rules still stand, so a match may
    /// sit under an ignored path.
    Gitignored,
    /// `edit_code` renamed a symbol in the declaration file only: the language server resolved no
    /// reference elsewhere, yet other source files name the old identifier.
    RenameDeclarationOnly,
    /// `edit_code` removed a symbol, and a text sweep finds source files that still name it.
    RemovedStillNamed,
}

impl Cause {
    /// The exact text stored in `tool_calls.completeness_cause`. A contract with every reader
    /// of the database: change a value and the readers' queries go quiet.
    pub(crate) fn as_column(self) -> &'static str {
        match self {
            Cause::NoServer => "no_server",
            Cause::ServerFailed => "server_failed",
            Cause::WalkIncomplete => "walk_incomplete",
            Cause::SearchCut => "search_cut",
            Cause::IndexCold => "index_cold",
            Cause::LspSparse => "lsp_sparse",
            Cause::ScanIncomplete => "scan_incomplete",
            Cause::CallSitesExceedRefs => "call_sites_exceed_refs",
            Cause::HopsUnanalyzed => "hops_unanalyzed",
            Cause::GlobStarved => "glob_starved",
            Cause::BinaryOnly => "binary_only",
            Cause::HiddenSkipped => "hidden_skipped",
            Cause::Gitignored => "gitignored",
            Cause::RenameDeclarationOnly => "rename_declaration_only",
            Cause::RemovedStillNamed => "removed_still_named",
        }
    }
}

tokio::task_local! {
    /// Scoped around exactly one tool call's future by `UsageRecorder::record_content` and
    /// drained there. Inside a scope `None` means the call recorded no cause, which becomes
    /// the column's NULL.
    pub(crate) static CAUSE_SINK: RefCell<Option<Cause>>;
}

/// Record the cause of this call's warning.
///
/// Replaces, never merges: the last writer owns the call's cause. Outside a scope it does
/// nothing, so a test calling a tool directly must not panic.
pub(crate) fn record(cause: Cause) {
    let _ = CAUSE_SINK.try_with(|sink| *sink.borrow_mut() = Some(cause));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Outside a scope `record` is inert and does not panic, which a bare `CAUSE_SINK.with`
    /// would. Every direct tool test runs this path.
    #[test]
    fn record_outside_a_scope_is_a_silent_no_op() {
        record(Cause::NoServer);
    }

    /// The column text is a contract: pin every value.
    #[test]
    fn the_column_values_are_stable() {
        assert_eq!(Cause::NoServer.as_column(), "no_server");
        assert_eq!(Cause::ServerFailed.as_column(), "server_failed");
        assert_eq!(Cause::WalkIncomplete.as_column(), "walk_incomplete");
        assert_eq!(Cause::SearchCut.as_column(), "search_cut");
        assert_eq!(Cause::IndexCold.as_column(), "index_cold");
        assert_eq!(Cause::LspSparse.as_column(), "lsp_sparse");
        assert_eq!(Cause::ScanIncomplete.as_column(), "scan_incomplete");
        assert_eq!(
            Cause::CallSitesExceedRefs.as_column(),
            "call_sites_exceed_refs"
        );
        assert_eq!(Cause::HopsUnanalyzed.as_column(), "hops_unanalyzed");
        assert_eq!(Cause::GlobStarved.as_column(), "glob_starved");
        assert_eq!(Cause::BinaryOnly.as_column(), "binary_only");
        assert_eq!(Cause::HiddenSkipped.as_column(), "hidden_skipped");
        assert_eq!(Cause::Gitignored.as_column(), "gitignored");
        assert_eq!(
            Cause::RenameDeclarationOnly.as_column(),
            "rename_declaration_only"
        );
        assert_eq!(Cause::RemovedStillNamed.as_column(), "removed_still_named");
    }

    /// Inside a scope a later record replaces an earlier one, and a fresh scope starts empty.
    #[tokio::test]
    async fn the_last_record_wins_and_a_fresh_scope_starts_empty() {
        let seen = CAUSE_SINK
            .scope(RefCell::new(None), async {
                let before = CAUSE_SINK.with(|s| *s.borrow());
                record(Cause::SearchCut);
                record(Cause::NoServer);
                (before, CAUSE_SINK.with(|s| *s.borrow()))
            })
            .await;
        assert_eq!(seen, (None, Some(Cause::NoServer)));
    }
}
