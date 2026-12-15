//! The `uses` count of a single-file `symbols` overview: for each top-level symbol, how many
//! places the language server reports as using it, counted within a time budget.
//!
//! Horizon entry `2026-11-30-one-call-for-a-whole-file-question-symbols-that-carry-each`
//! (decision of 2026-11-30): the pass keeps up to `MAX_IN_FLIGHT` requests open and stops at its
//! budget, no longer waiting for any request still open (it is not dropped: a drop sends the server a
//! cancel, which breaks pyright), because one `textDocument/references` request can
//! last 8 to 82 s while the median lasts 6 to 200 ms. Rows keep their source order. A row whose
//! count is missing is `Unknown`, never 0.

use std::path::Path;
use std::time::Duration;

use crate::lsp::ops::LspClientOps;
use crate::symbol_model::{SymbolInfo, SymbolKind};

/// The budget of one overview, from the horizon decision.
// cap-class: NOT_A_CAP — a deadline on the counting pass, not a bound on the rows returned; a row it does not reach shows `uses=?` and the `[uses]` line says the count is partial, so nothing shortened is presented as complete
pub(super) const USES_BUDGET: Duration = Duration::from_secs(2);

/// How many `references` requests the pass keeps in flight at once.
// cap-class: NOT_A_CAP — bounds how many requests are open at once, not what the overview returns; a row the budget never reaches shows `uses=?` and the `[uses]` line says the count is partial, so nothing shortened is presented as complete
pub(super) const MAX_IN_FLIGHT: usize = 8;

/// What the pass knows about one top-level symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Uses {
    /// The server answered: this many places use the symbol (its own declaration excluded).
    Count(usize),
    /// No number: the request failed, ran out of budget, or returned no settled count.
    Unknown,
    /// A row a use count does not describe (a module, an `impl` block): no field is shown.
    NotApplicable,
}

/// The outcome of one pass, one entry per input symbol, in order.
#[derive(Debug)]
pub(super) struct UsesPass {
    pub rows: Vec<Uses>,
    /// The budget ran out before every eligible row had a number.
    pub spent: bool,
    /// The pass started inside the language server's cold-start window.
    pub warming: bool,
    /// How many counted rows have every place in the definition file. While the server starts, such a
    /// count is provisional: a server that has not loaded the other files of the project answers a
    /// file's own declaration and its own calls only (the `references` tool's `ExternalZero`).
    pub file_local: usize,
}

/// Count the uses of each top-level symbol of `path` until `budget` is spent.
///
/// Up to [`MAX_IN_FLIGHT`] requests run at once, so one slow request does not hold back the rows
/// after it. The rows keep their source order. At the deadline the pass stops waiting for a request still
/// open and leaves it running (see `ask_row`), and a row not yet asked is never asked.
///
/// It returns a boxed future on purpose: the `Send` bound of the stream below is then proved here,
/// where every lifetime is a parameter of this function. Left unboxed, the compiler cannot prove
/// it for the callers' futures (`implementation of Send is not general enough`).
pub(super) fn count_uses<'a>(
    client: std::sync::Arc<dyn LspClientOps>,
    path: &'a Path,
    lang: &'a str,
    symbols: &'a [SymbolInfo],
    budget: Duration,
) -> futures::future::BoxFuture<'a, UsesPass> {
    use futures::{FutureExt, StreamExt};

    async move {
        // With only a declaration the server can still be building its reference index.
        // Use the startup state at the beginning of the pass for every row and its hint.
        let warming = client.cold_start_window_open();
        let deadline = tokio::time::Instant::now() + budget;
        // Built up front: a future does nothing until the stream polls it, so the limit below
        // still decides how many requests are open. A `map` closure inside the stream made the
        // compiler infer a closure valid for every lifetime (`FnOnce is not general enough`).
        let mut asks = Vec::with_capacity(symbols.len());
        for (i, sym) in symbols.iter().enumerate() {
            let client = client.clone();
            asks.push(async move { (i, ask_row(&client, path, lang, sym, deadline).await) });
        }
        // Unordered on purpose: `buffered` keeps a finished row in its window until every row
        // before it is delivered, so one hung head row would shut the window on the rest.
        let mut done: Vec<(usize, Answer)> = futures::stream::iter(asks)
            .buffer_unordered(MAX_IN_FLIGHT)
            .collect()
            .await;
        done.sort_by_key(|(i, _)| *i);
        let answers: Vec<Answer> = done.into_iter().map(|(_, a)| a).collect();

        let spent = answers.iter().any(|a| matches!(a, Answer::OutOfBudget));
        let file_local = answers
            .iter()
            .filter(|a| matches!(a, Answer::Row(Uses::Count(n), true) if *n > 0))
            .count();
        let rows = answers
            .into_iter()
            .map(|a| match a {
                Answer::Row(Uses::Count(0), _) if warming => Uses::Unknown,
                Answer::Row(row, _) => row,
                Answer::OutOfBudget => Uses::Unknown,
            })
            .collect();
        UsesPass {
            rows,
            spent,
            warming,
            file_local,
        }
    }
    .boxed()
}

/// Ask for one row before `deadline`. A named function, not a closure: a closure that borrows
/// here makes the compiler lose the `Send` bound of the stream's futures.
///
/// The request runs in a task of its own. At the deadline the pass stops waiting for the task and
/// does not stop the task: dropping a request future sends the server `$/cancelRequest`, and
/// pyright answers every later `references` request with an internal error after one (measured
/// directly; bug `2026-12-01-a-dropped-lsp-request-sends-cancelrequest-and-pyright-then`). The
/// cut request ends when the server answers; nothing reads its answer.
async fn ask_row(
    client: &std::sync::Arc<dyn LspClientOps>,
    path: &Path,
    lang: &str,
    sym: &SymbolInfo,
    deadline: tokio::time::Instant,
) -> Answer {
    if !has_use_count(sym) {
        return Answer::Row(Uses::NotApplicable, false);
    }
    if tokio::time::Instant::now() >= deadline {
        return Answer::OutOfBudget;
    }
    let (client, path_owned, lang) = (client.clone(), path.to_path_buf(), lang.to_string());
    let (line, col) = (sym.start_line, sym.start_col);
    let task = tokio::spawn(async move { client.references(&path_owned, line, col, &lang).await });
    match tokio::time::timeout_at(deadline, task).await {
        // The budget ended while the request was open: stop waiting, leave the request running.
        Err(_) => Answer::OutOfBudget,
        // The task panicked, or the request failed: no number.
        Ok(Err(_)) | Ok(Ok(Err(_))) => Answer::Row(Uses::Unknown, false),
        // An empty answer: with `includeDeclaration` a server that has resolved the symbol returns
        // at least the declaration, so `[]` means "not answered".
        Ok(Ok(Ok(locations))) if locations.is_empty() => Answer::Row(Uses::Unknown, false),
        Ok(Ok(Ok(locations))) => Answer::Row(
            Uses::Count(uses_among(&locations, path, sym.start_line)),
            all_in_file(&locations, path),
        ),
    }
}

/// One row's result before the pass folds it into a [`Uses`].
enum Answer {
    /// The row's number, and whether every place the server named is in the definition file.
    Row(Uses, bool),
    /// The deadline passed before the row was asked, or while its request was open.
    OutOfBudget,
}

/// Put each row's number on its JSON symbol (`uses`: a count, or `null` when unknown; a row a
/// count does not describe gets no field), and return the one line that says why a number is
/// missing, or `None` when every eligible row has one. `symbols` and `pass.rows` line up.
pub(super) fn attach_uses(symbols: &mut [serde_json::Value], pass: &UsesPass) -> Option<String> {
    let mut eligible = 0;
    let mut counted = 0;
    for (symbol, row) in symbols.iter_mut().zip(&pass.rows) {
        match row {
            Uses::Count(n) => {
                eligible += 1;
                counted += 1;
                symbol["uses"] = serde_json::json!(n);
            }
            Uses::Unknown => {
                eligible += 1;
                symbol["uses"] = serde_json::Value::Null;
            }
            Uses::NotApplicable => {}
        }
    }
    if counted == eligible {
        // Every row has a number, but a number from this file alone is provisional while the
        // server starts: say so, so the agent asks again instead of counting with grep.
        return (pass.warming && pass.file_local > 0).then(|| {
            format!(
                "uses: {} of the counts name places in this file alone. The language server is \
                 still starting and may not have loaded the other files. Call again later or use \
                 references for one symbol.",
                pass.file_local
            )
        });
    }
    let reason = if pass.spent {
        format!("the {} s budget is spent", USES_BUDGET.as_secs())
    } else {
        "the language server did not confirm the other counts".to_string()
    };
    // A number missing right after the server started is not a verdict: say so, so the agent asks
    // again instead of counting with grep.
    let retry = if pass.warming {
        ". The language server is still starting. Call again later or use references for one symbol."
    } else {
        ""
    };
    Some(format!(
        "uses counted for {counted} of {eligible} symbols: {reason}{retry}"
    ))
}

/// Whether a use count describes the row: a module or an `impl` block has no uses of its own.
fn has_use_count(sym: &SymbolInfo) -> bool {
    let is_impl_block =
        sym.name == "impl" || sym.name.starts_with("impl ") || sym.name.starts_with("impl<");
    sym.kind != SymbolKind::Module && !is_impl_block
}

/// Whether every location of an answer is in `def_file`: the server named no place elsewhere.
fn all_in_file(locations: &[lsp_types::Location], def_file: &Path) -> bool {
    let def_file = crate::util::fs::strip_verbatim(def_file);
    locations
        .iter()
        .all(|l| crate::fs::uri_to_path(l.uri.as_str()).is_some_and(|p| p == *def_file))
}

/// The locations of an answer that are not the symbol's own declaration. A server that ignores
/// `includeDeclaration` does not list it, and then nothing is subtracted.
fn uses_among(locations: &[lsp_types::Location], def_file: &Path, def_line: u32) -> usize {
    let def_file = crate::util::fs::strip_verbatim(def_file);
    let is_declaration = |loc: &lsp_types::Location| {
        loc.range.start.line == def_line
            && crate::fs::uri_to_path(loc.uri.as_str()).is_some_and(|p| p == *def_file)
    };
    let declarations = locations
        .iter()
        .filter(|l| is_declaration(l))
        .count()
        .min(1);
    locations.len() - declarations
}
