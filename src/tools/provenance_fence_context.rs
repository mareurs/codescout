//! Request-scoped provenance protection. This is not run_command's telemetry effect.
//
// `scope_root` returns before any fence work on `not(unix)`, so the helpers only its Unix
// arm calls have no reader on that target (bug 17fa244491a90b49). The allow is scoped to
// this module and to `not(unix)`: dead code on Unix is still an error.
#![cfg_attr(not(unix), allow(dead_code))]
use super::core::types::ToolContext;
#[cfg(unix)]
use super::native_provenance_fence::canonical_checkout;
use super::native_provenance_fence::Fence;
use super::ClientIdentity;
use crate::error::RecoverableError;
use rmcp::model::Content;
use serde_json::{json, Map, Value};
use std::future::Future;
use std::path::Path;
use std::sync::Arc;

struct Scope {
    fence: Arc<Fence>,
    coordination: Arc<Fence>,
    trusted_formatter: bool,
    certificate: Option<Value>,
    child_prepared: std::cell::Cell<bool>,
}

tokio::task_local! { static FENCE: Scope; }

fn is_foreground_formatter(name: &str, input: &Value) -> bool {
    name == "run_command"
        && matches!(
            input.get("command").and_then(Value::as_str),
            Some("bash bundled/fmt-mine.sh" | "./bundled/fmt-mine.sh")
        )
        && ["run_in_background", "interactive"].iter().all(|key| {
            input
                .get(*key)
                .is_none_or(|value| value == &Value::Bool(false))
        })
}

fn certificate(
    name: &str,
    input: &Value,
    meta: Option<&Map<String, Value>>,
    client: Option<&ClientIdentity>,
    fence: &Fence,
    coordination: &Fence,
) -> anyhow::Result<Option<Value>> {
    if !is_foreground_formatter(name, input)
        || !client.is_some_and(|client| client.name == "codex-mcp-client")
    {
        return Ok(None);
    }
    let Some(meta) = meta else {
        return Ok(None);
    };
    let Some(proof) = meta.get("codex/nativeExecutionProvenance") else {
        return Ok(None);
    };
    if proof.get("fence_capability") != Some(&Value::Bool(true)) {
        return Ok(None);
    }
    if super::native_provenance_fence::has_unverified_shell(coordination.root())? {
        return Err(RecoverableError::new(
            "UNKNOWN: uncertified shell descendants remain possible in this coordination domain",
        )
        .into());
    }
    let refuse = || {
        RecoverableError::new(
            "native provenance checkpoint is not bound to this formatter invocation/fence",
        )
    };
    let checkpoint = proof.get("checkpoint").ok_or_else(refuse)?;
    let identity = checkpoint.get("identity").ok_or_else(refuse)?;
    let call_id = meta
        .get("codex/toolCallId")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(refuse)?;
    if identity.get("root") != meta.get("sessionId")
        || identity.get("thread") != meta.get("threadId")
        || checkpoint.get("call_id").and_then(Value::as_str) != Some(call_id)
        || proof
            .get("fence")
            .and_then(|value| value.get("root"))
            .and_then(Value::as_str)
            != fence.root().to_str()
        || proof
            .get("fence")
            .and_then(|value| value.get("generation"))
            .and_then(Value::as_u64)
            != Some(fence.generation())
        || proof.get("coordination_generation").and_then(Value::as_u64)
            != Some(coordination.generation())
        || proof.get("coordination_root").and_then(Value::as_str) != coordination.root().to_str()
    {
        return Err(refuse().into());
    }
    Ok(Some(json!({
        "checkpoint":checkpoint, "invocation_id":call_id,
        "fence_root":fence.root(), "fence_generation":fence.generation(),
        "coordination_generation":coordination.generation(), "coordination_root":coordination.root(),
    })))
}

pub(crate) async fn scope<F>(
    ctx: &ToolContext,
    writing: bool,
    name: &str,
    input: &Value,
    meta: Option<&Map<String, Value>>,
    result_meta: &mut Option<rmcp::model::Meta>,
    future: F,
) -> anyhow::Result<Vec<Content>>
where
    F: Future<Output = anyhow::Result<Vec<Content>>>,
{
    if !writing && name != "run_command" {
        return future.await;
    }
    let root = ctx
        .agent
        .require_project_root_for(ctx.workspace_override.as_deref())
        .await?;
    let client = ctx.client_identity();
    scope_root(&root, writing, name, input, meta, client.as_ref(), async {
        let result = future.await;
        if name == "run_command" {
            *result_meta = if FENCE
                .try_with(|scope| !scope.child_prepared.get())
                .unwrap_or(false)
            {
                Some(rmcp::model::Meta(Map::from_iter([(
                    "codescout/noShellSpawn".into(),
                    json!({"version": 1}),
                )])))
            } else {
                result
                    .as_ref()
                    .ok()
                    .and_then(|blocks| completed_formatter_receipt(blocks))
            };
        }
        result
    })
    .await
}

fn completed_formatter_receipt(blocks: &[Content]) -> Option<rmcp::model::Meta> {
    FENCE
        .try_with(|scope| {
            if !scope.child_prepared.get() {
                return None;
            }
            let certificate = scope.certificate.as_ref()?;
            let text = &blocks.first()?.as_text()?.text;
            let result: Value = serde_json::from_str(text).ok()?;
            if result.get("exit_code").and_then(Value::as_i64) != Some(0) {
                return None;
            }
            Some(rmcp::model::Meta(Map::from_iter([(
                "codescout/verifiedFormatter".into(),
                json!({
                    "version": 1,
                    "call_id": certificate.get("invocation_id")?,
                    "root": certificate.get("fence_root")?,
                }),
            )])))
        })
        .ok()
        .flatten()
}

async fn scope_root<F>(
    root: &Path,
    writing: bool,
    name: &str,
    input: &Value,
    meta: Option<&Map<String, Value>>,
    client: Option<&ClientIdentity>,
    future: F,
) -> anyhow::Result<Vec<Content>>
where
    F: Future<Output = anyhow::Result<Vec<Content>>>,
{
    if !writing && name != "run_command" {
        return future.await;
    }
    #[cfg(not(unix))]
    {
        // Nothing can be fenced on this target; the arguments exist for the Unix arm.
        let _ = (root, input, meta, client);
        future.await
    }
    #[cfg(unix)]
    {
        // Bug d291b97d9e69edef: nothing under a missing root can be fenced, and
        // `workspace(action="activate")` (a write) is the call every write refusal
        // prescribes. Fencing it on the removed active root would fail it with a bare
        // `No such file or directory`, so it runs unfenced. Only activation: today
        // `Workspace::is_write` (src/tools/config/mod.rs) is true only for
        // `action == "activate"`, and a future workspace write action must not skip the
        // fence by riding on this pass-through.
        if writing
            && name == "workspace"
            && input.get("action").and_then(Value::as_str) == Some("activate")
            && matches!(root.try_exists(), Ok(false))
        {
            return future.await;
        }
        // Cwd does not confine a shell's write targets. A per-user coordination
        // lease closes effects from another checkout or server/profile as well.
        let domain = super::native_provenance_fence::coordination_root()?;
        let formatter = is_foreground_formatter(name, input);
        let native_proof = client.is_some_and(|client| client.name == "codex-mcp-client")
            && meta
                .and_then(|meta| meta.get("codex/nativeExecutionProvenance"))
                .and_then(|proof| proof.get("fence_capability"))
                == Some(&Value::Bool(true));
        let trusted_formatter = formatter && native_proof;
        // Scope decision (bug 91b5ffce06ede31a): the approved design motivates exclusivity by
        // native checkpoint validity through the formatter's last write, so only a formatter
        // that can use a checkpoint takes the leases exclusively. Before this change every
        // foreground formatter did, which also kept concurrent writers away from formatters
        // without a proof; that extra behavior is removed deliberately, and they now share the
        // leases like any other command. `trusted_formatter` is only eligibility: an eligible
        // call is still refused below when its proof does not validate.
        let acquire = |root: &Path| {
            if trusted_formatter {
                Fence::try_acquire(root)
            } else {
                Fence::try_participate(root)
            }
        };
        let mut coordination = acquire(&domain).map_err(|error| {
            RecoverableError::new(format!(
                "native provenance coordination refused dispatch: {error}"
            ))
        })?;
        let root = canonical_checkout(root).or_else(|_| root.canonicalize())?;
        let mut fence = acquire(&root).map_err(|error| {
            RecoverableError::new(format!("native provenance fence refused dispatch: {error}"))
        })?;
        if trusted_formatter {
            super::trusted_formatter::verify(&root, input).map_err(|error| {
                RecoverableError::new(format!(
                    "UNKNOWN: trusted formatter closure is unavailable: {error}"
                ))
            })?;
        }
        let certificate = certificate(name, input, meta, client, &fence, &coordination)?;
        coordination.bump()?;
        fence.bump()?;
        FENCE
            .scope(
                Scope {
                    fence: Arc::new(fence),
                    coordination: Arc::new(coordination),
                    trusted_formatter,
                    certificate,
                    child_prepared: std::cell::Cell::new(false),
                },
                future,
            )
            .await
    }
}

/// Called before every supported shell spawn, including detached supervisors.
pub(crate) fn apply_to_shell(command: &mut tokio::process::Command) -> anyhow::Result<()> {
    command
        .env_remove("CODESCOUT_NATIVE_PROVENANCE")
        .env_remove("CODESCOUT_PROVENANCE_FENCE_FD")
        .env_remove("CODESCOUT_PROVENANCE_FENCE_ROOT")
        .env_remove("CODESCOUT_PROVENANCE_FENCE_GENERATION")
        .env_remove("CODESCOUT_PROVENANCE_COORDINATOR_FD")
        .env_remove("CODESCOUT_PROVENANCE_COORDINATOR_ROOT")
        .env_remove("CODESCOUT_PROVENANCE_COORDINATOR_GENERATION");
    FENCE
        .try_with(|scope| -> anyhow::Result<()> {
            if scope.trusted_formatter {
                super::trusted_formatter::apply_environment(command.as_std_mut());
            } else {
                mark_before_unverified_child(scope)?;
            }
            scope
                .coordination
                .apply_to_command_named(command.as_std_mut(), "CODESCOUT_PROVENANCE_COORDINATOR")?;
            scope.fence.apply_to_command(command.as_std_mut())?;
            if let Some(certificate) = &scope.certificate {
                command.env(
                    "CODESCOUT_NATIVE_PROVENANCE",
                    serde_json::to_string(certificate)?,
                );
            }
            scope.child_prepared.set(true);
            Ok(())
        })
        .unwrap_or(Ok(()))
}

// Persist uncertainty while the request still holds its shared leases, before
// an unverified child can start or cancellation can drop those leases.
fn mark_before_unverified_child(scope: &Scope) -> anyhow::Result<()> {
    if !scope.child_prepared.get() {
        super::native_provenance_fence::mark_unverified_shell(scope.coordination.root())?;
        scope.child_prepared.set(true);
    }
    Ok(())
}

/// The telemetry snapshot can run repository-configured Git hooks.
pub(crate) fn prepare_git_observation() -> anyhow::Result<()> {
    FENCE
        .try_with(|scope| {
            anyhow::ensure!(
                !scope.trusted_formatter,
                "Git observation is outside the trusted formatter closure"
            );
            mark_before_unverified_child(scope)
        })
        .unwrap_or(Ok(()))
}

#[cfg(all(test, unix))]
#[path = "provenance_fence_context_tests.rs"]
mod tests;
