//! `update_entry` patched one entry of a params ledger. Codescout writes no augmentation params, so
//! every call is refused, from the raw arguments (no strict parse: the first call reaches the
//! refusal, whatever it carries), before any row is ensured, any worktree forked or any byte
//! written, on the derived arm and the old arm alike.

use super::ToolContext;
use anyhow::Result;
use serde_json::Value;

/// The refusal, naming the document by the `id` the caller passed (any other shape: a neutral
/// noun).
fn refusal(args: &Value) -> anyhow::Error {
    let doc = args
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("the document");
    super::params_refusal::params_write_refusal(doc).into()
}

/// The part of `call` that cannot write: the refusal itself. See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    Err(refusal(args))
}

pub async fn call(_ctx: &ToolContext, args: Value) -> Result<Value> {
    Err(refusal(&args))
}
