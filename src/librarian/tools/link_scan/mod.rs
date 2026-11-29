// src/librarian/tools/link_scan/mod.rs
//! `librarian(action="link_scan")` — report the citations of this checkout that do not resolve.
//!
//! The checkout's derived index derives every citation edge from the files on each read, so
//! there is nothing to materialize: `write=true` is refused and the report reads the index's
//! edges (`derived_report`). `extract` is the citation grammar of the body text, which
//! `derived_report` reads for the legacy forms and the index build reads for entry sections;
//! `diff` holds `CITES_REL`, the `rel` of a citation edge row.

pub mod diff;
pub mod extract;

mod derived_report;

use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;

use super::scope::Scope;
use super::{LibrarianRecoverableError, ToolContext};

/// Caps on findings carried inline in the response.
// cap-class: RESULT_CAP link_scan.findings — probed
const FINDINGS_CAP: usize = 50;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    scope: Option<Scope>,
    /// Refused on every checkout: the report writes nothing.
    #[serde(default)]
    write: bool,
    /// Skip this many findings per array before filling it. Default 0.
    #[serde(default)]
    findings_offset: Option<usize>,
    /// Cap on findings carried per array. Defaults to [`FINDINGS_CAP`].
    #[serde(default)]
    findings_limit: Option<usize>,
}

/// A window into a findings array: skip `offset` findings, then keep up to `limit`.
///
/// The arrays are capped for budget reasons and the population was not reachable any
/// other way. Measured on this repo 2026-08-30: `dangling` produced 637 findings into a
/// 50-entry array — **7.8%** — so a reader who searched a bucket and found nothing had
/// searched almost none of it. `4c063b4e` made that truncation *visible*; the window
/// makes the remainder *reachable*, which is the step (3) that bug file left open
/// (`docs/issues/archive/2026-08-30-link-scan-truncation-is-accurate-and-unreachable.md`).
///
/// `counts.by_kind` is deliberately NOT windowed: it is the only complete view of the
/// distribution, and it is what lets a *zero* be answered without paging at all.
#[derive(Clone, Copy)]
struct FindingWindow {
    offset: usize,
    limit: usize,
}

/// Are there findings past the end of the window the caller received?
///
/// This is the `truncated` flag's meaning, and it is deliberately NOT `total > shown`.
/// The two agree only while `offset == 0`, which is why the older form survived: every
/// call was the first page. With paging they diverge exactly where it matters — on the
/// last page of 637 at `offset = 600`, `total > shown` is true while nothing remains, so
/// a caller who paged all the way to the end would be told the list was still cut. The
/// flag would then be wrong only for the reader who did the most work to trust it.
///
/// Saturating because `offset` is caller-supplied and may exceed `total`; the sum must
/// not wrap into a "more beyond" answer on a window that is entirely past the end.
fn more_beyond(w: FindingWindow, total: usize, shown: usize) -> bool {
    w.offset.saturating_add(shown) < total
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let args: Args = serde_json::from_value(args).map_err(|e| {
        LibrarianRecoverableError::with_hint(
            format!("link_scan: bad args: {e}"),
            "see librarian(action=\"link_scan\") input schema",
        )
    })?;
    let project = super::derived_checkout_for_read(ctx)?;
    if args.write {
        return Err(LibrarianRecoverableError::new(
            derived_report::WRITE_REFUSAL,
        ));
    }
    if !matches!(args.scope.unwrap_or(Scope::Project), Scope::Project) {
        return Err(LibrarianRecoverableError::new(
            derived_report::SCOPE_REFUSAL,
        ));
    }
    let window = FindingWindow {
        offset: args.findings_offset.unwrap_or(0),
        limit: args.findings_limit.unwrap_or(FINDINGS_CAP),
    };
    derived_report::report(ctx, project, window).await
}

#[cfg(test)]
mod derived_report_tests;
