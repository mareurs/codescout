use super::{LibrarianRecoverableError, ToolContext};
use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

/// The arguments `update_entry` still validates (a malformed call is answered in the tool's own
/// words); the call itself refuses whatever they say.
#[derive(Deserialize)]
#[allow(dead_code)]
struct Args {
    id: String,
    entry_collection: String,
    entry_id: String,
    #[serde(default = "default_fields")]
    fields: Value,
}

fn default_fields() -> Value {
    json!({})
}

/// Argument parse for `update_entry`: pure, no catalog or filesystem access. `call` runs it
/// first, and [`preflight`] runs it alone so the worktree write guard can sit behind it.
fn parse_args(args: Value) -> Result<Args> {
    // `append_entry` names its payload `entry`; this action names its patch
    // `fields`. Nothing in the action name says which noun applies, so `entry` is
    // a natural guess — and an undeclared key is dropped before it reaches the
    // handler, which turned that guess into an empty patch and a success envelope.
    // Catch it by name so the error can say which parameter to use, instead of the
    // generic "nothing to patch" the catalog layer would give.
    // docs/issues/archive/2026-08-16-update-entry-ignores-an-unknown-patch-param-and-reports-success.md
    //
    // Refused whenever `entry` is present, not only when `fields` is absent. The
    // first version carried an `&& args.get("fields").is_none()` conjunct, which
    // narrowed the guard to the case that had been tested and let the both-present
    // call drop `entry` exactly as before — measured 2026-08-16:
    // `entry={"status":"done","task":"SENTINEL"}` + `fields={"status":"open"}`
    // returned `changed_fields: ["status"]` with the row's `task` untouched. Same
    // defect shape as the edit_file guard that covered one write path of three.
    if args.get("entry").is_some() {
        return Err(LibrarianRecoverableError::with_hint(
            "update_entry: `entry` is append_entry's parameter — this action takes `fields`"
                .to_string(),
            "Re-send the patch as fields={...}. `entry` is the whole row for a NEW entry; \
             `fields` is the subset to change on an existing one."
                .to_string(),
        ));
    }
    let a: Args = serde_json::from_value(args).map_err(|e| {
        super::deser_error(e, "update_entry", "doc(action=\"update_entry\") requires 'id', 'entry_collection' and 'entry_id'", "e.g. doc(action=\"update_entry\", id=\"<key>\", entry_collection=\"observations\", entry_id=\"T-17\", fields={\"status\": \"closed\"}). This patches ONE row; patch={params:...} would replace the whole collection.")
    })?;
    if !a.fields.is_object() {
        return Err(LibrarianRecoverableError::new(
            "update_entry: `fields` must be a JSON object",
        ));
    }
    Ok(a)
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// `update_entry` patched one entry of a params ledger, which codescout no longer writes: every
/// call is refused, before any row is ensured, any worktree forked or any byte written, on the
/// derived arm and the old arm alike.
pub async fn call(_ctx: &ToolContext, args: Value) -> Result<Value> {
    let a = parse_args(args)?;
    Err(super::params_refusal::params_write_refusal(&a.id).into())
}
