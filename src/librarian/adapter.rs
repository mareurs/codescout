//! The librarian's side of its host boundary: build the librarian runtime, decide whether a
//! call writes (the cross-process write guard keys on it), and carry a librarian refusal
//! across as a host [`crate::error::RecoverableError`]. The MCP wrapper that uses these lives
//! in `crate::tools::librarian_adapter`; the box CLI and `codescout call` use them too.
//!
//! Builder is fallible and best-effort: when no workspace.toml is
//! discoverable from cwd the librarian tools are simply absent — codescout
//! continues to serve its own tools.

use std::sync::Arc;

use serde_json::Value;

use crate::librarian::tools::ToolContext as LibToolContext;

/// Build the librarian runtime, with the environment inputs supplied explicitly so
/// tests can point it at a tempdir workspace/db without `set_var`. See
/// [`crate::librarian::LibrarianEnv`].
///
/// There was an env-reading `try_build_runtime` wrapper beside this; it had zero
/// callers and was deleted 2026-08-16. Every caller already has a `LibrarianEnv`.
pub async fn try_build_runtime_with(
    lsp: Arc<dyn crate::lsp::LspProvider>,
    env: &crate::librarian::LibrarianEnv,
) -> Option<Arc<LibToolContext>> {
    match crate::librarian::build_tool_context_with(lsp, env).await {
        Ok(ctx) => Some(Arc::new(ctx)),
        Err(err) => {
            tracing::info!("librarian disabled: {err:#}");
            None
        }
    }
}

/// Does this call mutate anything the cross-process write guard protects?
///
/// **Reads are the closed set; everything else is a write.** The inverse —
/// enumerating the writes — is what got this wrong twice. The `artifact` arm
/// listed five mutating actions while the dispatcher routed three more
/// (`graft`, `append_entry`, `update_entry`), all unguarded; `append_entry`
/// exists *because* concurrent sessions race on entry-id allocation. The bug
/// report that found those three then missed a fourth, a `librarian` action
/// whose prune mode ran a `DELETE` on the catalog and whose export mode
/// appended to a committed file. Two independent enumerations of one small
/// set, both short.
///
/// The asymmetry settles the direction. An unlisted **read** is merely
/// over-serialised — it takes a lock nobody was contending for. An unlisted
/// **write** races, on a checkout that routinely carries five or more
/// concurrent sessions. So a new action, and via the final arm a new
/// librarian *tool*, is guarded on the day it is added; opting out is a
/// deliberate edit to a read set right here.
///
/// **`doctor` is a read, and it is a long one.** It writes nothing: a call with a `fix` is
/// refused by the handler before anything is read (E8-6 Ruling C). Guarding it would hold the
/// write lock for the length of a diagnostic and block every other session's writes behind it,
/// and a read-only activation would answer a `fix` with "File writes are disabled" instead of
/// the refusal that names the remedy.
///
/// docs/issues/archive/2026-09-02-is-write-omits-five-mutating-actions-so-the-write-guard-never-fires.md
///
/// Task 4 folded the `artifact_event` tool into `doc` (`event_create` /
/// `event_list`); `event_list` joins the doc read-set below, `event_create`
/// falls through the `doc` arm's default (write), same as every other
/// mutating `doc` action.
pub(crate) fn librarian_call_is_write(tool_name: &str, input: &Value) -> bool {
    let action = input.get("action").and_then(Value::as_str);
    match tool_name {
        // CRUD tool. find/get/graph/state_at/event_list are
        // the only reads; create, update, move, delete, link,
        // append_entry, update_entry, event_create and augment all mutate, as
        // does any action added after this line.
        //
        // The exception is an action `doc` does not advertise, or none: the handler
        // refuses it before any arm runs (`artifact::is_unknown_action`), so it cannot
        // write. Calling it a write made a read-only activation answer
        // `doc(action="read")` with "File writes are disabled" instead of naming the
        // action, and took the write lock for nothing. The default above still holds
        // for every ADVERTISED action, which is where a new mutating one appears.
        // docs/issues/archive/2026-11-08-unknown-doc-action-is-refused-as-a-read-only-write.md
        "doc" => {
            action.is_some_and(|a| !crate::librarian::tools::artifact::is_unknown_action(a))
                && !matches!(
                    action,
                    Some("find" | "get" | "graph" | "state_at" | "event_list")
                )
        }
        "librarian" => match action {
            // An action `librarian` does not advertise, or none, is refused by the handler
            // before any arm runs (`librarian::is_unknown_action`), so it cannot write.
            // Calling it a write made a read-only activation answer
            // `librarian(action="frobnicate")` with "File writes are disabled" instead of
            // naming the action. The default at the bottom still holds for every ADVERTISED
            // action, which is where a new mutating one appears.
            // docs/issues/archive/2026-11-09-unknown-librarian-action-is-refused-as-a-read-only-write.md
            None => false,
            Some(a) if crate::librarian::tools::librarian::is_unknown_action(a) => false,
            // Unconditional reads.
            //
            // `status` is here for a reason stronger than "it happens not to
            // write": left to the `_ => true` default it would acquire the
            // cross-process write lock, which a running `reindex` holds — so
            // the call would block until the run it is asking about finished,
            // then truthfully report that nothing is running. That is a new
            // instrument reproducing the exact non-discrimination the bug it
            // fixes is about. Pinned by
            // `librarian_status_is_a_read_or_it_cannot_observe_a_running_reindex`.
            Some("context" | "tracker_design" | "workspace_state_at" | "status" | "doctor") => {
                false
            }
            // Conditional arms, and the polarities are NOT uniform — do not
            // copy one onto another. link_scan and audit_doc_refs read by default and
            // opt IN (`write`, `write_baseline`: the second writes the baseline file);
            // legibility_scan never writes.
            Some("legibility_scan") => false,
            Some("link_scan") => input.get("write").and_then(Value::as_bool) == Some(true),
            Some("audit_doc_refs") => {
                input.get("write_baseline").and_then(Value::as_bool) == Some(true)
            }
            // reindex, and anything added later.
            _ => true,
        },
        // Every librarian tool is wrapped by the blanket map over
        // `lib_all_tools()` above, so this arm catches tools added later. It
        // returns `true` for the reason the arms above default to write: an
        // unclassified tool that mutates is the failure mode, and an
        // unclassified tool that reads costs only serialisation.
        _ => true,
    }
}

/// Whether this librarian call must hold the checkout's cross-process write lock
/// (`.codescout/write.lock`).
///
/// `librarian(action="reindex")` writes only the rebuildable derived vectors store and its
/// sidecar (never tracked files or the document catalog), and takes its own single-flight
/// [`VectorsLock`](crate::librarian::derived::build_lock::VectorsLock) instead. Keeping it
/// classified as a write in [`librarian_call_is_write`] preserves `--read-only` and
/// `security.file_write_enabled = false` enforcement while letting concurrent writers proceed
/// during a reindex.
pub(crate) fn librarian_call_takes_write_lock(tool_name: &str, input: &Value) -> bool {
    if tool_name == "librarian" && input.get("action").and_then(Value::as_str) == Some("reindex") {
        return false;
    }
    librarian_call_is_write(tool_name, input)
}

/// `doc()` actions that mutate the catalog or its backing files — the set
/// [`crate::tools::librarian_adapter::LibrarianAdapter`]'s `call` runs `preflight` against before
/// dispatch. Read actions (`find`, `get`, `graph`, `state_at`, `event_list`) write nothing and are
/// exempt.
pub(crate) fn is_mutating_doc_action(action: &str) -> bool {
    matches!(
        action,
        "create"
            | "update"
            | "move"
            | "delete"
            | "link"
            | "append_entry"
            | "update_entry"
            | "rekey_prefix"
            | "event_create"
            | "augment"
    )
}
/// Whether THIS `doc()` call can write, which is what pre-dispatch validation is keyed on —
/// not the action name alone. [`is_mutating_doc_action`] is the superset of names;
/// this narrows it by the one argument that decides whether a call applies.
///
/// `delete` is a dry run unless `force=true` (`tools/delete.rs`:
/// `if !a.force.unwrap_or(false)` returns a preview built from catalog reads alone). A preview
/// writes nothing, so it reaches the tool unchanged and answers "what would this do?".
///
/// Anything other than an absent, null or boolean-`false` `force` counts as applying: a
/// string `"true"`, a number, an object. Such a call is validated ahead of dispatch, and that
/// is the safe direction: validation must never be skipped for a call that can write bytes.
/// (`artifact::preflight` answers a malformed call with its own validation error.)
///
/// **`rekey_prefix` is not narrowed**, although it is also a dry run by default: its preview
/// writes nothing, and validating it ahead of dispatch costs nothing (its `preflight` is the pure
/// argument parse). `doc_call_can_write_is_keyed_on_the_effect_not_the_action_name` pins it.
/// docs/issues/archive/2026-10-06-the-worktree-write-guard-keys-on-the-doc-action-name-and-refuses-previews-and-malformed-calls.md
pub(crate) fn doc_call_can_write(input: &Value) -> bool {
    let action = input.get("action").and_then(Value::as_str).unwrap_or("");
    if !is_mutating_doc_action(action) {
        return false;
    }
    if action == "delete" {
        return !matches!(
            input.get("force"),
            None | Some(Value::Null) | Some(Value::Bool(false))
        );
    }
    true
}

/// Whether a successful `doc()` write response actually mutated files on disk.
///
/// False for dry-run previews (`applied: false` from `rekey_prefix`, `dry_run: true`) and for
/// no-op deletes of already-removed working-tree files (`deleted: false` from `delete::call_gone`).
pub(crate) fn doc_write_result_mutated(result: &Value) -> bool {
    result.get("applied").and_then(Value::as_bool) != Some(false)
        && result.get("deleted").and_then(Value::as_bool) != Some(false)
        && result.get("dry_run").and_then(Value::as_bool) != Some(true)
}

/// Bridge a librarian-side `RecoverableError` into the host `RecoverableError`
/// so `route_tool_error`'s exact-type `downcast_ref` matches it (→ `isError:
/// false`, sibling parallel calls not aborted). The two types are distinct
/// (`crate::librarian::tools::RecoverableError` has `{message, hint}`;
/// `crate::error::RecoverableError` has `{message, guidance, extra}`), and the
/// librarian tools construct the former. Without this bridge every librarian
/// recoverable condition falls through to the fatal branch in `route_tool_error`
/// and hard-fails, aborting sibling parallel calls — exactly what the type
/// exists to prevent. See
/// docs/issues/archive/2026-07-10-librarian-recoverable-error-downcast-never-matches.md.
///
/// `codescout call` (`src/cli/call.rs`) applies it too, so a script sees the body the MCP caller
/// sees. The refusal's `kind` crosses with it, so a caller of the command-line door (the box
/// verbs) matches a refusal by class.
pub(crate) fn bridge_recoverable_error(e: anyhow::Error) -> anyhow::Error {
    match e.downcast::<crate::librarian::tools::LibrarianRecoverableError>() {
        Ok(lib) => {
            let bridged = match lib.hint {
                Some(h) => crate::error::RecoverableError::with_hint(lib.message, h),
                None => crate::error::RecoverableError::new(lib.message),
            };
            bridged.with_kind(lib.kind).into()
        }
        Err(orig) => orig,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reindex_is_a_write_but_does_not_take_the_write_lock() {
        for input in [
            json!({"action": "reindex"}),
            json!({"action": "reindex", "scope": "project"}),
            json!({"action": "reindex", "reembed": true}),
        ] {
            assert!(
                librarian_call_is_write("librarian", &input),
                "reindex stays classified as a write for read-only gating: {input}"
            );
            assert!(
                !librarian_call_takes_write_lock("librarian", &input),
                "reindex must not take .codescout/write.lock: {input}"
            );
        }
    }

    #[test]
    fn other_librarian_and_doc_writes_still_take_the_write_lock() {
        for (tool, input, expected) in [
            (
                "librarian",
                json!({"action": "link_scan", "write": true}),
                true,
            ),
            (
                "librarian",
                json!({"action": "link_scan", "write": false}),
                false,
            ),
            ("librarian", json!({"action": "link_scan"}), false),
            (
                "librarian",
                json!({"action": "audit_doc_refs", "write_baseline": true}),
                true,
            ),
            ("librarian", json!({"action": "audit_doc_refs"}), false),
            ("librarian", json!({"action": "status"}), false),
            ("librarian", json!({"action": "doctor"}), false),
            ("doc", json!({"action": "create"}), true),
            ("doc", json!({"action": "update"}), true),
            ("doc", json!({"action": "append_entry"}), true),
            ("doc", json!({"action": "find"}), false),
            ("doc", json!({"action": "get"}), false),
        ] {
            assert_eq!(
                librarian_call_is_write(tool, &input),
                expected,
                "is_write({tool}, {input})"
            );
            assert_eq!(
                librarian_call_takes_write_lock(tool, &input),
                expected,
                "takes_write_lock({tool}, {input})"
            );
        }
    }

    // mutation: return true for `applied: false`, `deleted: false`, or `dry_run: true`, or false
    // for a real mutating response.
    #[test]
    fn doc_write_result_mutated_excludes_previews_and_noop_deletes() {
        assert!(!doc_write_result_mutated(
            &json!({"rel_path": "docs/a.md", "applied": false})
        ));
        assert!(!doc_write_result_mutated(
            &json!({"rel_path": "docs/a.md", "deleted": false})
        ));
        assert!(!doc_write_result_mutated(
            &json!({"rel_path": "docs/a.md", "dry_run": true})
        ));
        assert!(doc_write_result_mutated(
            &json!({"rel_path": "docs/a.md", "deleted": true})
        ));
        assert!(doc_write_result_mutated(
            &json!({"rel_path": "docs/a.md", "applied": true})
        ));
        assert!(doc_write_result_mutated(&json!({"updated": true})));
        assert!(doc_write_result_mutated(
            &json!({"key": "a", "rel_path": "docs/a.md"})
        ));
    }
}
