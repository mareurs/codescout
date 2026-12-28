//! Configuration and project management tools.

use super::{parse_bool_param, Tool, ToolContext};
use crate::tools::library::{ListLibraries, RegisterLibrary};
use crate::util::fs::to_forward_slash;
use serde_json::{json, Value};
use std::path::PathBuf;

mod activation_index;
mod activation_text;
use activation_text::activation_text;
pub(crate) use activation_text::ACTIVATION_HEAD;

pub struct Workspace;

#[async_trait::async_trait]
impl Tool for Workspace {
    fn name(&self) -> &str {
        "workspace"
    }

    /// `action="activate"` reaches `auto_register_deps`, which persists
    /// `.codescout/libraries.json` (`src/library/auto_register.rs:64-65`) — a real
    /// filesystem write that must take the cross-process write lock
    /// (`src/server.rs:1048-1055`, `:534-539` consume this). `status` and
    /// `list_projects` are pure reads and must stay unlocked, or every read
    /// serialises behind the write lock alongside genuine writers.
    ///
    /// `is_write` is per-CALL, not per-tool (`Tool::is_write` takes `&Value`; see
    /// `Memory::is_write` for the same pattern), so switching on
    /// `action` here locks exactly the mutating dispatch branches (`activate`, and
    /// `register_library`, which also persists `.codescout/libraries.json`) and none of the others.
    /// Fixes `docs/issues/archive/2026-09-03-workspace-activate-writes-libraries-json-outside-the-write-lock.md`.
    fn is_write(&self, input: &Value) -> bool {
        matches!(
            input.get("action").and_then(Value::as_str),
            Some("activate" | "register_library")
        )
    }
    /// `activate` is the exit from a write block, and the call every write refusal prescribes.
    /// It stays `is_write` (it persists `.codescout/libraries.json` and takes the lock), but
    /// must not be refused by the read-only state it exists to change. `status` and
    /// `list_projects` are reads and never reach the write gate at all.
    fn lifts_write_block(&self, input: &Value) -> bool {
        input.get("action").and_then(Value::as_str) == Some("activate")
    }

    /// Mixed: `status`/`list_projects` read, `activate` writes — it calls
    /// `auto_register_deps`, which persists `.codescout/libraries.json`
    /// (`src/library/auto_register.rs:64-65`). Re-activating the same root re-registers
    /// nothing, so the write is additive and idempotent.
    ///
    /// `is_write` agrees, per call: it returns `true` for `action="activate"` and `false` for
    /// the read-only actions, so the activate path takes the cross-process write lock. See
    /// `docs/issues/archive/2026-09-03-workspace-activate-writes-libraries-json-outside-the-write-lock.md`.
    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::additive_closed()
    }

    fn description(&self) -> &str {
        "Project workspace operations. Actions: \
         `activate` (switch project; `path`), \
         `status`, `list_projects`."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["activate", "status", "list_projects"],
                    "description": "Required unless post_compact=true."
                },
                "path": {
                    "type": "string",
                    "description": "activate: a project path or workspace project id."
                },
                "post_compact": {
                    "type": "boolean",
                    "description": "Flush all LSP clients after context compaction. Implies action='status' when action is omitted."
                }
            }
        })
    }

    async fn call(&self, mut input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        // `action="post_compact"` is the flag spelled as an action: do what the agent meant,
        // and say so in the response (`corrections`) so the documented form is learned.
        let read_as_flag = is_post_compact_action(&input);
        if read_as_flag {
            if let Some(obj) = input.as_object_mut() {
                obj.remove("action");
                obj.insert("post_compact".into(), json!(true));
            }
        }
        let post_compact = input
            .get("post_compact")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let action = match input.get("action").and_then(|v| v.as_str()) {
            Some(a) => a,
            None if post_compact => "status",
            None => {
                return Err(crate::error::RecoverableError::with_hint(
                    "workspace requires 'action' parameter",
                    "Pass action='activate' | 'status' | 'list_projects' | 'libraries' | 'register_library'.",
                )
                .into());
            }
        };
        match action {
            "activate" => ActivateProject.call(input, ctx).await,
            "status" => {
                let mut out = ProjectStatus.call(input, ctx).await?;
                if read_as_flag {
                    if let Some(obj) = out.as_object_mut() {
                        obj.insert(
                            "corrections".into(),
                            json!({ "action": "read action='post_compact' as post_compact=true; pass post_compact=true, no action, next time" }),
                        );
                    }
                }
                Ok(out)
            }
            "libraries" => ListLibraries.call(input, ctx).await,
            "register_library" => RegisterLibrary.call(input, ctx).await,
            "list_projects" => {
                let full = ProjectStatus.call(json!({}), ctx).await?;
                Ok(json!({ "workspace": full.get("workspace") }))
            }
            other => Err(crate::error::RecoverableError::with_hint(
                format!("unknown workspace action: {}", other),
                "Valid actions: 'activate', 'status', 'list_projects', 'libraries', 'register_library'.",
            )
            .into()),
        }
    }

    /// An activation is read by an agent and parsed by nothing, so it goes out as text. Every
    /// other action stays JSON.
    fn inline_text(&self, result: &Value) -> Option<String> {
        result.get("moved").map(|_| activation_text(result))
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        // `activate` responses carry `auto_libs` or `project_root` at the top level;
        // `status` responses carry `index`/`memory_staleness`; `list_projects` carries
        // only `workspace`. Use shape detection.
        if result["libraries"].is_array() {
            ListLibraries.format_compact(result)
        } else if result.get("moved").is_none()
            && result.get("name").is_some()
            && result.get("language").is_some()
        {
            RegisterLibrary.format_compact(result)
        } else if result.get("moved").is_some() {
            // `moved` is the one field every activation carries and no other action does.
            Some(format_activate_project(result))
        } else {
            Some(format_project_status(result))
        }
    }
    fn relevant_guide_topic(&self, _result: &Value) -> Option<&str> {
        // `workspace-state` — the guide about home/foreign activation and the
        // restore-before-you-finish rule — is the one this tool's caller is about to
        // need. Until 2026-08-16 nothing fired it at all: `a926fdf5` moved the subagent
        // workspace-pinning rule out of the always-loaded `server_instructions` slice
        // into that file to fit the 2200-byte cap, and the file had no trigger, so the
        // rule stopped reaching anyone. It is the measured instance of BL-25.
        //
        // This arm used to return SESSION_OPENING_GUIDE. That was already redundant:
        // `ActivateProject::call` governs the bootstrap topic itself — re-arming
        // it via `PROJECT_SCOPED` on a genuine project switch, or wiping it along
        // with everything else via the blunt clear when no rendezvous is active
        // (same-project re-activation touches neither). The opener's trigger
        // (`engines::emitters::emit_session_opener`, `src/engines/emitters.rs`:
        // fires when that topic is absent from the ledger) is already downstream
        // of that logic regardless
        // of what this arm returns, so returning it here would only be a second,
        // redundant path to the same effect. `post_compact_rearms_guide_hints`
        // covers the separate `ProjectStatus` clear.
        //
        // See `docs/issues/archive/2026-08-16-cap-evicted-guidance-lands-in-guides-nothing-triggers.md`.
        Some("workspace-state")
    }
}

pub struct ActivateProject;
impl ActivateProject {
    pub const NAME: &'static str = "activate_project";
}

/// True when a `workspace` request spells the compaction flag as an action
/// (`action="post_compact"`); shared by `Workspace::call` and the server's gate re-arm.
pub(crate) fn is_post_compact_action(input: &Value) -> bool {
    input.get("action").and_then(|v| v.as_str()) == Some("post_compact")
}

/// Topics forgotten on a genuine project switch. Deliberately just the one:
/// the tool-contract guides the model already holds stay valid across a switch,
/// and re-sending them is the waste this phase exists to remove.
///
/// Tied to `SESSION_OPENING_GUIDE` by construction rather than a second copy
/// of the literal: that's the exact topic the opener trigger in
/// `Tool::call_content` keys on, so the two must never drift apart.
pub(crate) const PROJECT_SCOPED: &[&str] = &[crate::prompts::SESSION_OPENING_GUIDE];

pub struct ProjectStatus;

#[async_trait::async_trait]
impl Tool for ActivateProject {
    fn name(&self) -> &str {
        Self::NAME
    }
    fn description(&self) -> &str {
        "Switch the active project to the given path. All subsequent tool calls \
         operate relative to this project root. Until the project is onboarded, the \
         response names its primary language, manifest and entry points."
    }
    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["path"],
            "properties": {
                "path": { "type": "string", "description": "Absolute path to the project root" }
            }
        })
    }
    async fn call(&self, input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        // Not the shared `path` hint: this one is a project root, not a file. BL-3 Class B.
        let path = super::require_str_param_or_hint(
            &input,
            "path",
            &[],
            "Pass the project directory, e.g. path=\"/home/me/work/myrepo\" — a workspace \
             project id also works. This is a directory, not a file; \
             workspace(action=\"list_projects\") shows valid project ids, including \
             auto-discovered sub-projects.",
        )?;

        // A subagent moves only itself: it never reaches the server-wide activation below.
        if let Some(caller) = crate::session_key::current_agent_caller().filter(|c| c.is_subagent) {
            // While the default project is lost, an unrooted, unpinned subagent passing any
            // non-absolute path (bare id, ".", "./api", "api/") would otherwise resolve against
            // the start workspace and pin itself to the wrong root.
            if !std::path::Path::new(path).is_absolute()
                && ctx.workspace_override.is_none()
                && caller.root.is_none()
            {
                if let Some(refusal) = ctx.agent.lost_default_non_absolute(path, true, false).await
                {
                    return Err(refusal.into());
                }
            }
            return activate_for_subagent(path, caller, ctx).await;
        }

        // While the default project is lost after a server death, any bare id or relative path
        // ("api", ".", "./api", "api/", ".\\api") would resolve against the start workspace or cwd
        // instead of the workspace the agent worked in. Refuse every non-absolute path and name
        // the full path.
        if !std::path::Path::new(path).is_absolute() {
            if let Some(refusal) = ctx
                .agent
                .lost_default_non_absolute(path, false, false)
                .await
            {
                return Err(refusal.into());
            }
        }
        let by_id = !path.contains('/') && !path.contains('\\');

        // Check `lost_member_workspace` BEFORE `focus_target`: if a lost workspace B was nested
        // inside start workspace A (e.g. `/A/B/api`), `focus_target` would otherwise match it as a
        // member of A instead of restoring workspace B. When the lost workspace IS the current
        // default workspace (e.g. `/A/sub` inside `/A`), `focus_target` stays the right path.
        let lost_restore_ws = if by_id {
            None
        } else {
            std::fs::canonicalize(path)
                .ok()
                .and_then(|canon| ctx.agent.lost_member_workspace(&canon))
        };

        // Focus-switch path: a member of the CURRENT workspace, named either by bare
        // project id or by a path that resolves to that project's root. Returns
        // early — never reaches root resolution below, so the guide ledger stays
        // untouched.
        //
        // The path form exists because without it the two spellings of one project
        // resolved to different memory stores. A path built a STANDALONE workspace
        // rooted at the target, where the sub-project is its own root, so
        // `memory_dir_for_project` returned `<sub>/.codescout/memories` — the
        // directory nothing writes to for a project that is a workspace member. No
        // reader could repair that downstream: `Agent::activate` calls
        // `inner.workspaces.clear()`, so the parent workspace and its per-project
        // tree are gone before any reader runs. The fix has to be here, in which
        // workspace gets built.
        //
        // Scoped deliberately, and each exclusion is load-bearing:
        //   * The ROOT project is excluded from the PATH form. Its two layouts
        //     already coincide, so there is no defect to fix — and routing it here
        //     would change what "return home by path" does to the guide ledger,
        //     which is a far commoner call than this bug. The bare-id form still
        //     accepts it, exactly as before.
        //   * A FOREIGN repo cannot match, being no member of the loaded workspace,
        //     so the switch-away semantics the hint assumes are untouched.
        //
        // docs/issues/archive/2026-08-27-activate-by-path-bypasses-workspace-memory-resolution.md
        let focus_target: Option<String> = {
            let inner = ctx.agent.inner.read().await;
            let skip_for_foreign_lost_ws = lost_restore_ws
                .as_deref()
                .is_some_and(|ws_root| inner.default_workspace_root.as_deref() != Some(ws_root));
            if skip_for_foreign_lost_ws {
                None
            } else {
                inner.default_workspace().and_then(|ws| {
                    let target = if by_id {
                        None
                    } else {
                        Some(std::fs::canonicalize(path).ok()?)
                    };
                    ws.projects
                        .iter()
                        .filter(|p| {
                            by_id || p.discovered.relative_root != std::path::Path::new(".")
                        })
                        .find(|p| match &target {
                            None => p.discovered.id == path,
                            Some(target) => {
                                std::fs::canonicalize(ws.root.join(&p.discovered.relative_root))
                                    .map(|abs| abs == *target)
                                    .unwrap_or(false)
                            }
                        })
                        .map(|p| p.discovered.id.clone())
                })
            }
        };
        if let Some(project_id) = focus_target {
            ctx.agent.activate_within_workspace(&project_id).await?;
            let scenario = if ctx.agent.is_home().await {
                HintScenario::ReturnToHome
            } else {
                HintScenario::SwitchAway
            };
            let project_root = ctx
                .agent
                .require_project_root_for(ctx.workspace_override.as_deref())
                .await?;
            let prewarm_langs = ctx
                .agent
                .with_project_at(ctx.workspace_override.as_deref(), |p| {
                    Ok(p.config.project.languages.clone())
                })
                .await
                .unwrap_or_default();
            crate::lsp::prewarm_lsp_background(
                ctx.lsp.clone(),
                project_root.clone(),
                &prewarm_langs,
            );
            let auto_registered =
                crate::library::auto_register::auto_register_deps(&project_root, ctx).await;
            // A by-id switch moves where unpinned calls resolve exactly as a path
            // activation does, so it is recorded and guarded the same way. It was not,
            // which left this move invisible to the harmed party's notice.
            let caller = crate::session_key::current_caller();
            let concurrent_warning = ctx
                .agent
                .note_activation(&project_root, caller.as_deref())
                .await;
            let mut resp = build_activation_response(ctx, scenario, &auto_registered).await?;
            if let Some(w) = concurrent_warning {
                if let Some(obj) = resp.as_object_mut() {
                    obj.insert("concurrent_activation_warning".to_string(), json!(w));
                }
            }
            return Ok(resp);
        }

        // Full-activation path
        let root = PathBuf::from(path);
        if !root.is_dir() {
            return Err(crate::error::RecoverableError::with_hint(
                format!("path '{}' is not a directory", path),
                "Provide an absolute path to an existing directory.",
            )
            .into());
        }
        let root = root.canonicalize().unwrap_or(root);

        // Re-arm the guide ledger BEFORE `Agent::activate` below mutates
        // `default_workspace_root`, or this comparison always reads "same
        // project" and the whole feature is inert. Both sides are already
        // canonical (see `Agent::activate`'s doc comment) — no redundant
        // `canonicalize()` here.
        let switched = {
            let inner = ctx.agent.inner.read().await;
            inner.default_workspace_root.as_deref() != Some(root.as_path())
        };
        // The way back to the home root is not a new project for the model: the
        // session opened with the bootstrap guide and still holds it.
        let to_home = ctx.agent.home_root().await.as_deref() == Some(root.as_path());
        {
            let mut led = ctx.guide_hints_emitted.lock();
            if led.rendezvous_active() {
                // A companion hook is reporting in, so a `/clear` is visible to us
                // via the rendezvous poll elsewhere — safe to re-arm only the
                // project-scoped topic on a genuine switch, leaving the
                // tool-contract guides the model already holds untouched.
                if switched && !to_home {
                    let held_opener = led.contains(crate::prompts::SESSION_OPENING_GUIDE);
                    led.re_arm(
                        PROJECT_SCOPED,
                        crate::tools::guide_ledger::RearmCause::ProjectSwitch,
                    );
                    // The guide text is project-agnostic and the model holds it: a short
                    // reminder ("load what this project knows") is what a new project
                    // needs. Only set, never cleared here: a restart may already be pending.
                    if held_opener {
                        led.set_reminder_pending(true);
                    }
                }
            } else {
                // No rendezvous ⇒ a `/clear` is invisible to this server ⇒ surgical
                // re-arming could starve a new conversation that kept the old
                // session key. Keep the blunt, always-safe behaviour.
                led.clear(crate::tools::guide_ledger::RearmCause::Activate);
            }
        }

        let had_home = ctx.agent.home_root().await.is_some();
        let mut timer = crate::perf::PhaseTimer::start("activate_project");

        // When recovering a lost non-root workspace member by its full path, restore the parent
        // workspace with focus on that member so workspace-scoped memories stay intact.
        // Errors (e.g. corrupt parent project.toml or lock failure) propagate and keep the
        // default project lost; only `Ok(false)` (the parent loaded cleanly and no longer lists
        // this directory as a member) falls back to standalone activation with an explicit note.
        let restore_ws = lost_restore_ws.or_else(|| ctx.agent.lost_member_workspace(&root));
        let mut standalone_fallback_note: Option<String> = None;
        let restored_member = match &restore_ws {
            Some(ws_root) => {
                let restored = ctx
                    .agent
                    .activate_member_in_workspace(ws_root.clone(), &root)
                    .await?;
                if !restored {
                    standalone_fallback_note = Some(format!(
                        "Previous parent workspace '{}' no longer lists '{}' as a member; \
                         opened as a standalone project.",
                        to_forward_slash(ws_root),
                        to_forward_slash(&root),
                    ));
                }
                restored
            }
            None => false,
        };
        if !restored_member {
            ctx.agent.activate(root.clone()).await?;
        }
        timer.lap("agent_activate");

        let prewarm_langs = ctx
            .agent
            .with_project_at(ctx.workspace_override.as_deref(), |p| {
                Ok(p.config.project.languages.clone())
            })
            .await
            .unwrap_or_default();
        crate::lsp::prewarm_lsp_background(ctx.lsp.clone(), root.clone(), &prewarm_langs);

        let scenario = if !had_home {
            HintScenario::FirstActivation
        } else if ctx.agent.is_home().await {
            // `switched` was read before `Agent::activate` moved the default root. When the
            // root did not change, nothing was returned to: the server was already here.
            // Albert's finding A-102.
            if switched {
                HintScenario::ReturnToHome
            } else {
                HintScenario::AlreadyHome
            }
        } else {
            HintScenario::SwitchAway
        };

        let caller = crate::session_key::current_caller();
        let concurrent_warning = ctx.agent.note_activation(&root, caller.as_deref()).await;
        timer.lap("note_activation");
        let auto_registered = crate::library::auto_register::auto_register_deps(&root, ctx).await;
        timer.lap("auto_register_deps");
        let mut resp = build_activation_response(ctx, scenario, &auto_registered).await?;
        timer.lap("build_response");
        if let Some(w) = concurrent_warning {
            if let Some(obj) = resp.as_object_mut() {
                obj.insert("concurrent_activation_warning".to_string(), json!(w));
            }
        }
        if let Some(note) = standalone_fallback_note {
            if let Some(obj) = resp.as_object_mut() {
                obj.insert("workspace_restore_note".to_string(), json!(note));
            }
        }
        timer.finish();
        Ok(resp)
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        Some(format_activate_project(result))
    }
}

#[async_trait::async_trait]
impl Tool for ProjectStatus {
    fn name(&self) -> &str {
        "project_status"
    }

    fn description(&self) -> &str {
        "Active project state: languages, embedding model, index health summary, and memory staleness. \
         Pass post_compact=true after context compaction to flush stale LSP position caches — \
         clients restart lazily on the next LSP call. \
         Call index_status() for detailed index info and live progress."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "post_compact": {
                    "type": "boolean",
                    "description": "Set true after context compaction to flush stale LSP position caches. \
                                    LSP clients restart lazily on the next navigation call."
                }
            }
        })
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        use crate::agent::IndexingState;

        // --- PostCompact cache flush ---
        if parse_bool_param(&input["post_compact"]) {
            ctx.lsp.shutdown_all().await;
            // Re-arm guide hints: compaction summarized the guide bodies out
            // of context, so allow them to re-inject. A bare /mcp restart
            // re-arms the session-opening guide only, on any non-empty
            // reloaded ledger (see `CodeScoutServer::from_parts_with_env`,
            // src/server.rs) — every other topic survives a restart.
            // Compaction clears everything. See
            // docs/issues/archive/2026-06-14-get-guide-reinjects-on-mcp-restart.md.
            //
            // NOT gated on `rendezvous_active()` — that attempt was reverted, and the
            // reason still holds: liveness says nothing about compaction, so gating on
            // it would mean a genuine compaction never re-arms the ledger for any
            // session with a live companion.
            //
            // Gated instead on the EVENT: the companion's SessionStart hook records
            // its `source` in the rendezvous slot (`hook_source`), `inherited_stamp`
            // carries it across `/mcp`, and `call_tool_inner` copies it onto the live
            // ledger. Only a POSITIVE "the last session start was not a compaction"
            // skips the clear — the measured case, a mistaken call after a plain
            // `/mcp` reconnect (~49 KB re-delivered). Absent (hookless client, older
            // companion) or `compact`, the blunt clear runs exactly as before: this
            // degrades to over-serving, never to suppressing.
            // docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md
            let ledger = {
                let mut led = ctx.guide_hints_emitted.lock();
                let not_a_compaction = led.session_start_source().is_some_and(|s| s != "compact");
                if not_a_compaction {
                    "kept"
                } else {
                    led.clear(crate::tools::guide_ledger::RearmCause::PostCompact);
                    // The box CLI keeps the readmes it printed and its core card in `box-<id>`,
                    // ledgers of their own in the same directory; a compaction summarized the
                    // readmes out of context too, and they print again; the card does not.
                    // They sit under the conversation's key and under the id the server was
                    // spawned with, which a `/clear` does not change.
                    led.re_arm_box_ledgers(crate::tools::guide_ledger::RearmCause::PostCompact);
                    "cleared"
                }
            };
            tracing::info!(
                ledger,
                "PostCompact: flushed all LSP clients; they will restart lazily."
            );
            let mut out = json!({
                "flushed": true,
                "ledger": ledger,
                "hint": "LSP position caches cleared. Clients restart on the next navigation call \
                         (symbol_at, references), which pays the language-server start unless another \
                         session in this workspace is already holding it warm — the server is shared \
                         per workspace, not per session. If that first call stalls or times out, re-run it."
            });
            if ledger == "kept" {
                out["ledger_note"] = json!(
                    "Guide ledger kept: this conversation's last session start was not a compaction, \
                     so no guide was summarized out of context. After a real /compact the companion \
                     records it and this call clears the ledger."
                );
            }
            return Ok(out);
        }

        // --- Essential config + library section ---
        let (root, languages, embeddings_model, lib_count, lib_indexed) = ctx
            .agent
            .with_project_at(ctx.workspace_override.as_deref(), |p| {
                let lib_count = p.library_registry.all().len();
                let lib_indexed = p
                    .library_registry
                    .all()
                    .iter()
                    .filter(|e| e.indexed)
                    .count();
                Ok((
                    p.root.clone(),
                    p.config.project.languages.clone(),
                    p.config.embeddings.model_or_default(),
                    lib_count,
                    lib_indexed,
                ))
            })
            .await?;

        let mut result = json!({
            "project_root": to_forward_slash(&root),
            "languages": languages,
            "embeddings_model": embeddings_model,
            "libraries": { "count": lib_count, "indexed": lib_indexed },
        });

        // --- Serving-binary identity ---
        // Direction 3 of the zombie-server bug, at the only grain that is not
        // noise. The direction wanted a response to declare the build it came
        // from, and stalled on two design questions: what triggers it, and
        // whether "differs from the on-disk binary" is even the right predicate
        // — because a peer's rebuild makes every OTHER server stale while its
        // answers stay correct, so a per-response warning would cry wolf
        // continuously in exactly the multi-session case it exists to serve.
        // Measured on this host 2026-08-28: six of eight servers were running
        // unlinked binaries and answering fine.
        //
        // Reporting it on `status` dodges both questions rather than answering
        // them. There is no trigger to choose — the caller explicitly asked what
        // state it is in — and nothing cries wolf, because this is reported
        // state, not a warning. Unconditional, for the same reason: a field that
        // appears only when something is wrong cannot be used to confirm that
        // things are right, and "which build answered me?" is a question worth
        // being able to ask on a healthy day.
        //
        // Same facts `write_index_state_with_dirty` stamps into the
        // sidecar, from the same constructor, so what ANSWERED and what WROTE
        // are directly comparable without a /proc walk on either side.
        // docs/issues/archive/2026-08-26-zombie-servers-on-deleted-binaries-stamp-stale-config-into-shared-state.md
        {
            let w = crate::retrieval::index_state::current_writer();
            result["server"] = json!({
                "git_sha": w.git_sha,
                "git_dirty": w.git_dirty,
                "pid": w.pid,
                "exe_deleted": w.exe_deleted,
                "build_id": w.build_id,
            });
        }
        let client = ctx.client_name();
        let waiting =
            crate::server::swap::release_waiting(&ctx.agent, &ctx.output_buffer, client.as_deref())
                .await;
        if let Some(waiting) = waiting {
            result["server"]["release_waiting"] = waiting;
        }

        // --- Embedding backend section ---
        // Names the backend the *effective* config would resolve to right
        // now, plus which backends this binary was actually compiled with —
        // so a lean build stops silently disagreeing with a config that
        // names a backend it cannot load. `RetrievalConfig::from_env_and_project`
        // only reads env + project.toml (no network), same as the existing
        // Index section's `RetrievalClient::from_env` a few lines below.
        let retrieval_config =
            crate::retrieval::config::RetrievalConfig::from_env_and_project(Some(&root))?;

        // Overwrite the placeholder set above (`p.config.embeddings.model_or_default()`,
        // the raw project.toml-only copy) with the RESOLVED value — the two can diverge
        // whenever an env var overrides project.toml, which is exactly the "second copy"
        // `src/main.rs`'s divergence comment and Task 8 of
        // docs/plans/2026-09-17-embedding-config-consolidation.md both name.
        //
        // `effective_embedding_settings_for` reuses `retrieval_config` above rather than
        // resolving a second one, so this can never disagree with the backend
        // classification a few lines down — both read the SAME resolved struct.
        let effective = crate::retrieval::config::effective_embedding_settings_for(
            &retrieval_config,
            Some(&root),
        );
        result["embeddings_model"] = json!(effective.model.value);
        result["embeddings"] = json!({
            "model": { "value": effective.model.value, "source": effective.model.source },
            "url": { "value": effective.url.value, "source": effective.url.source },
            "api_key_set": { "value": effective.api_key_set.value, "source": effective.api_key_set.source },
            "dim": { "value": effective.dim.value, "source": effective.dim.source },
        });

        let mut compiled_in = Vec::new();
        if cfg!(feature = "remote-embed") {
            compiled_in.push("remote");
        }
        if cfg!(any(
            feature = "local-embed",
            feature = "local-embed-dynamic"
        )) {
            compiled_in.push("local-onnx");
        }
        // Route through `backend_is_local` — the single source of truth
        // `dense_only` and `guard_sparse` also read (`client.rs`) —
        // rather than re-deriving "is this local" from which backends happen
        // to be compiled in. The old rule ("url set? remote-http :
        // (local-onnx compiled in? local-onnx : unavailable)") never looked at
        // the model string at all, so an `ollama:`/`openai:` model with no url
        // was misreported as "local-onnx" whenever `local-embed` happened to
        // be compiled in (it is never local, regardless of that), and as
        // "unavailable" when it wasn't (it works fine over the network
        // either way).
        let names_remote =
            crate::retrieval::client::model_names_remote_backend(&retrieval_config.model);
        let backend = if retrieval_config.embedder_url.is_some() {
            "remote-http"
        } else if crate::retrieval::client::RetrievalClient::backend_is_local(&retrieval_config) {
            if compiled_in.contains(&"local-onnx") {
                "local-onnx"
            } else {
                // The configured model genuinely names a local backend this
                // binary cannot load. Saying so here is the whole point of
                // this block.
                "unavailable"
            }
        } else if names_remote && !compiled_in.contains(&"remote") {
            // Mirror of the local arm above, for the other direction. The model
            // names `ollama:`/`openai:`, but the arms that build those are
            // `remote-embed`-gated (a *default* feature, so this only happens on
            // a `--no-default-features` build) and this binary lacks them:
            // `create_embedder_with_config` has no compiled path and bails with
            // "Unknown model". Reporting "remote-http" claimed a working network
            // config for one that cannot build anything.
            // docs/issues/archive/2026-08-11-project-status-backend-misreports-bare-model-and-lean-build.md
            "unavailable"
        } else {
            "remote-http"
        };

        result["embedding_backend"] = json!(backend);
        result["embedding_compiled_in"] = json!(compiled_in);
        if backend == "unavailable" {
            // Two ways to be unavailable, and the actionable advice differs —
            // telling someone with an `ollama:` model to rebuild with
            // --features local-embed would send them to the wrong backend.
            result["embedding_hint"] = json!(if names_remote {
                "This binary has no remote embedding backend compiled in, but the \
                 configured model names one. Rebuild without --no-default-features \
                 (or with --features remote-embed), or point [embeddings].model at \
                 local:<model> and rebuild with --features local-embed."
            } else {
                "This binary has no local embedding backend compiled in, but the \
                 configured model names one. Rebuild with --features local-embed, \
                 or set [embeddings].url to an OpenAI-compatible endpoint."
            });
        }

        // --- Index section ---
        // Running state takes priority over DB stats.
        let indexing_state = ctx
            .agent
            .indexing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        if let IndexingState::Running {
            done,
            total,
            eta_secs,
        } = indexing_state
        {
            result["index"] = json!({
                "status": "running",
                "done": done,
                "total": total,
                "eta_secs": eta_secs,
                "hint": "Call index_status() for detailed breakdown.",
            });
        } else {
            // Resolve project_id + ask Qdrant for stats. When the retrieval
            // stack is offline or the project has no chunks indexed, fall
            // through to the same "not_indexed" envelope the legacy sqlite
            // path returned.
            let project_id = ctx
                .agent
                .with_project_at(ctx.workspace_override.as_deref(), |p| {
                    Ok(p.project_id().to_string())
                })
                .await?;
            let qdrant_stats =
                match crate::retrieval::client::RetrievalClient::from_env(Some(&root)).await {
                    Ok(client) => {
                        let coll = client.config.collection("code_chunks");
                        client.project_index_stats(&coll, &project_id).await.ok()
                    }
                    Err(_) => None,
                };
            match qdrant_stats {
                Some((chunks, files)) if chunks > 0 => {
                    // `chunks > 0` answers "is there an index", never "is it
                    // current". Let the git-sync state name the state instead of
                    // asserting the strong one from a non-emptiness check.
                    result["index"] = index_envelope(
                        chunks,
                        files,
                        crate::retrieval::index_state::git_sync_status(&root),
                    );
                }
                _ => {
                    result["index"] = json!({
                        "status": "not_indexed",
                        "hint": "Run codescout index to build the index.",
                    });
                }
            }
        }

        // --- Memory staleness section ---
        let staleness_result = ctx
            .agent
            .with_project_at(ctx.workspace_override.as_deref(), |p| {
                let memories_dir = p.root.join(".codescout").join("memories");
                crate::memory::anchors::check_all_memories(&p.root, &memories_dir)
            })
            .await;
        match staleness_result {
            Ok(staleness) => {
                result["memory_staleness"] = staleness;
            }
            Err(e) => {
                tracing::debug!("memory staleness check failed: {e}");
            }
        }

        // --- Workspace section ---
        // `projects` reports the LIVE, discovered workspace members — same source
        // `activate`'s workspace table already uses (`Agent::workspace_summary`) —
        // not just the declared `[[project]]` entries. A sub-project codescout
        // finds by manifest walk needs no declaration, so the declared array alone
        // used to under-report: a valid id `memory`/`symbols`/`activate` all accept
        // could be absent from the one surface documented as how to list them.
        // `depends_on` is the one field discovery cannot supply (nothing on disk
        // states a dependency edge), so it is still looked up from the declared
        // config by id, same as `Agent::workspace_summary`.
        // docs/issues/archive/2026-08-26-list-projects-reports-declared-projects-not-workspace-members.md
        let live_projects = ctx
            .agent
            .discovered_projects_at(ctx.workspace_override.as_deref())
            .await;
        // `workspace.toml` is repository content: bounded regular-file read, never a plain
        // `read_to_string` (a link to a FIFO held this call for ever).
        let workspace_info = if crate::config::workspace::workspace_config_path(&root).exists() {
            crate::config::workspace::load_workspace_config(&root).map(|ws| {
                json!({
                    "name": ws.workspace.name,
                    "projects": live_projects.iter().map(|p| {
                        let depends_on = ws.projects.iter()
                            .find(|e| e.id == p.id)
                            .map(|e| e.depends_on.clone())
                            .unwrap_or_default();
                        json!({
                            "id": p.id,
                            "root": to_forward_slash(&p.relative_root),
                            "languages": p.languages,
                            "depends_on": depends_on,
                        })
                    }).collect::<Vec<_>>(),
                    "resources": {
                        "max_lsp_clients": ws.resources.max_lsp_clients,
                        "idle_timeout_secs": ws.resources.idle_timeout_secs,
                    },
                })
            })
        } else {
            None
        };
        result["workspace"] = json!(workspace_info);

        Ok(result)
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        Some(format_project_status(result))
    }
}

/// Determines the hint text shown after activation.
enum HintScenario {
    /// First-ever activation (home project, session start)
    FirstActivation,
    /// Returning to the home project after visiting another
    ReturnToHome,
    /// Re-activating the project that was already the active home project
    AlreadyHome,
    /// Switching to a non-home project
    SwitchAway,
    /// A subagent's activate: only its own root changed.
    Subagent,
}

/// Opt-in: append the per-call `workspace=` pin to the switch-away hint.
///
/// Gated because it is the intervention under measurement in hamsa A-29, and the arms
/// have to differ in server behaviour without differing in binary — an env switch keeps
/// the comparison controlled where a rebuild between arms would not.
/// Default OFF preserves today's behaviour, which is arms A/B.
fn workspace_pin_notice_enabled() -> bool {
    pin_notice_enabled_from(
        std::env::var("CODESCOUT_WORKSPACE_PIN_NOTICE")
            .ok()
            .as_deref(),
    )
}

/// The pure half of the gate, so tests never touch real process env.
///
/// `docs/conventions/test-env-isolation.md` retired `EnvGuard` + `#[serial]` crate-wide:
/// it cannot coordinate with non-serial tests elsewhere that read the same var. Reading
/// env at the edge and testing the parse in isolation is the pattern that replaced it.
fn pin_notice_enabled_from(raw: Option<&str>) -> bool {
    matches!(raw, Some("1") | Some("true"))
}

/// The switch-away hint, rebuilt to teach the per-call pin. hamsa A-29.
///
/// **Conditions both instructions instead of appending one after the other.** The first
/// version appended the pin advice to the existing hint, producing adjacent sentences
/// that read "remember to `workspace(action='activate', …)` when done" and then "do not
/// activate" — a flat contradiction, caught by reading the real composed string out of a
/// failing test rather than by reading the source. Since A-26's finding is that competing
/// instructions are exactly what decides whether guidance lands, shipping that into an
/// arm would have measured a muddled instruction rather than the intended one. Each
/// clause now carries the condition under which it applies.
///
/// **Contrastive by design, not descriptive.** A-26 measured that naming a tool in a
/// routing line does not displace a strong competing prior; what moved its number was
/// explicitly contrasting the two and naming the wrong one. The prior here is the restore
/// instruction this text replaces, which normalises activate-then-restore as *the*
/// pattern.
///
/// The scope claim is the load-bearing half: `Agent::activate` mutates a single shared
/// project (`activate_replaces_previous_project`), so an agent that does not know
/// activation is server-global has no way to infer that it just clobbered a peer.
fn workspace_pin_contrast(prefix: &str, project_root: &str, home: &str) -> String {
    // Both paths are directories a caller copies into a call, so each is a JSON string literal.
    let project_root = crate::util::text::json_quote(project_root);
    let activate_home = crate::tools::guards::activate_call(home);
    format!(
        "{prefix} — activating is server-global: it replaced the active project for \
         every session on this server, not just yours. If other agents are working \
         concurrently, do not activate — pass workspace={project_root} on each call \
         instead, which scopes only your own calls. If you are the only agent here, \
         remember to {activate_home} when done."
    )
}

/// Best-effort Qdrant probe: does this project have any chunks indexed? Those of another
/// repository with the same name do not count.
///
/// Returns `false` when the retrieval stack is offline or the probe fails.
/// Used by `build_activation_response` to populate the `index.status` field —
/// callers treat `false` as "not indexed" and surface a build hint.
///
/// Asks `project_has_chunks`, NOT `project_index_stats`. The latter enumerates
/// every chunk in the project to count distinct files, which cannot finish inside
/// `FIRST_PROBE_TIMEOUT` on a real corpus — so this reported every large project as
/// unindexed and, because a timeout is deliberately not cached, repeated the whole
/// scan on every activation. See
/// `docs/issues/archive/2026-08-08-index-probe-scrolls-the-whole-corpus-to-answer-a-yes-no.md`.
async fn check_has_index(project_id: &str, project_root: &std::path::Path) -> bool {
    match crate::retrieval::client::RetrievalClient::from_env(Some(project_root)).await {
        Ok(client) => {
            let coll = client.config.collection("code_chunks");
            client.other_index_owner(project_id, project_root).is_none()
                && client
                    .project_has_chunks(&coll, project_id)
                    .await
                    .unwrap_or(false)
        }
        Err(_) => false,
    }
}

/// Session-scoped last-known index status per project id. Avoids a vector-store
/// round-trip on every activation: `index.status` is a hint field where
/// one-activation staleness is acceptable, a per-activation network probe is not.
static INDEX_STATUS_CACHE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, bool>>,
> = std::sync::OnceLock::new();

/// A slow or hung vector store must not stall the first activation. Sized for a
/// cold retrieval stack: the prior 500ms bound frequently timed out on the first
/// activation after a restart/sync. A timeout is NOT cached (see
/// `resolve_first_probe`), so a rare slow probe self-corrects on the next
/// activation instead of poisoning the session cache with a false `not_indexed`.
const FIRST_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

fn index_status_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, bool>> {
    INDEX_STATUS_CACHE.get_or_init(Default::default)
}

fn index_status_get(project_id: &str) -> Option<bool> {
    index_status_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(project_id)
        .copied()
}

fn index_status_put(project_id: &str, has_index: bool) {
    index_status_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(project_id.to_string(), has_index);
}

#[cfg(test)]
fn index_status_remove(project_id: &str) {
    index_status_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(project_id);
}
/// Decide the cached index-status value from a first-probe outcome.
/// `Some(v)` = the probe completed with result `v`; `None` = it timed out.
fn resolve_first_probe(project_id: &str, probe: Option<bool>) -> bool {
    match probe {
        // Completed probe → cache the definitive result.
        Some(v) => {
            index_status_put(project_id, v);
            v
        }
        // Timed out → report false for this call but do NOT cache it, so the
        // next activation re-probes instead of serving a poisoned negative.
        None => false,
    }
}

/// At most one detached refresh per project id at a time (thundering-herd guard).
static REFRESH_IN_FLIGHT: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::OnceLock::new();

/// Generous bound for the detached refresh — accumulation, not latency, is the risk.
const BACKGROUND_REFRESH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

fn refresh_begin(project_id: &str) -> bool {
    REFRESH_IN_FLIGHT
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(project_id.to_string())
}

fn refresh_end(project_id: &str) {
    REFRESH_IN_FLIGHT
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(project_id);
}

/// Cached wrapper: cache hit returns immediately and refreshes in a detached
/// task; first-per-session probe is bounded by `FIRST_PROBE_TIMEOUT`
/// (timeout => `false`, corrected by the background refresh on the next
/// activation).
pub(crate) async fn check_has_index_cached(
    project_id: &str,
    project_root: &std::path::Path,
) -> bool {
    if let Some(cached) = index_status_get(project_id) {
        if refresh_begin(project_id) {
            let pid = project_id.to_string();
            let root = project_root.to_path_buf();
            tokio::spawn(async move {
                if let Ok(fresh) =
                    tokio::time::timeout(BACKGROUND_REFRESH_TIMEOUT, check_has_index(&pid, &root))
                        .await
                {
                    index_status_put(&pid, fresh);
                }
                refresh_end(&pid);
            });
        }
        return cached;
    }
    let probe = tokio::time::timeout(
        FIRST_PROBE_TIMEOUT,
        check_has_index(project_id, project_root),
    )
    .await
    .ok();
    resolve_first_probe(project_id, probe)
}

/// What the activation says about the repo name: the one field to add to the response, if any.
///
/// * `repo_name_unconfirmed: {suggested, action, instruction}` when no `.codescout/repo.toml`
///   exists at the repo root and the user has not declined the dialog.
/// * `repo_name_error: "<one line>"` when the file exists and cannot be read: a name that cannot
///   be read is not an unconfirmed one, so no write is suggested over it.
/// * nothing when a name exists or the user declined.
///
/// Two small reads (`repo.toml`, then `project.toml` only when no name exists) and the suggestion;
/// no scan of other checkouts, no `elicit`, and a failure reports itself instead of failing the
/// activation. The decline marker is read raw from disk, as `onboarding` reads it.
fn repo_name_note(project_root: &std::path::Path) -> Option<(&'static str, Value)> {
    use crate::librarian::identity::repo_name;

    // Keys are repo-relative paths: the name file lives at the repo root, not the project root.
    let repo_root = crate::tools::onboarding::repo_root_of(project_root);
    match repo_name::read(&repo_root) {
        Ok(Some(_)) => None,
        Ok(None) if crate::tools::onboarding::repo_name_declined_at(project_root) => None,
        Ok(None) => {
            let suggested = repo_name::suggest(&repo_root);
            let action = format!("codescout onboard --repo-name {suggested}");
            // The same ask `codescout onboard` makes of its own caller: the command writes a
            // committed file, so the user confirms or edits the name first.
            let instruction = format!(
                "Ask the user to confirm or edit the repo name `{suggested}`, then run \
                 codescout onboard --repo-name <name>; the command writes the committed file \
                 .codescout/repo.toml. {}",
                crate::tools::onboarding::DECLINE_WAY_OUT
            );
            Some((
                "repo_name_unconfirmed",
                json!({
                    "suggested": suggested.as_str(),
                    "action": action,
                    "instruction": instruction,
                }),
            ))
        }
        Err(e) => {
            // The chain of a TOML error carries a multi-line snippet; its first line names the
            // file and the position.
            let chain = format!("{e:#}");
            let line = chain.lines().next().unwrap_or_default();
            Some((
                "repo_name_error",
                json!(format!(
                    "{line} (no repo name is suggested while the file cannot be read)"
                )),
            ))
        }
    }
}

/// `activate` by a subagent: give it a root of its own and leave the server's default,
/// guide ledger and activation record as they are.
async fn activate_for_subagent(
    path: &str,
    caller: crate::session_key::Caller,
    ctx: &ToolContext,
) -> anyhow::Result<Value> {
    let member_refusal = || {
        crate::error::RecoverableError::new(
            "sub-project focus is per server; pass project_id= or workspace= on the calls",
        )
    };
    let default_root = ctx.agent.default_workspace_root().await;
    // What a relative path is relative to: the pin, else the caller's root, else the default.
    let base = ctx
        .workspace_override
        .clone()
        .or(caller.root)
        .or_else(|| default_root.clone());
    // The workspaces whose members are refused: the default's and the caller's.
    let mut members = Vec::new();
    for (workspace_root, pin) in [(default_root, None), (base.clone(), base.as_deref())] {
        let Some(workspace_root) = workspace_root else {
            continue;
        };
        for project in ctx.agent.discovered_projects_at(pin).await {
            members.push((workspace_root.clone(), project));
        }
    }

    let by_id = !path.contains('/') && !path.contains('\\');
    if by_id && members.iter().any(|(_, p)| p.id == path) {
        return Err(member_refusal().into());
    }
    let target = match &base {
        Some(base) => base.join(path),
        None => PathBuf::from(path),
    };
    if !target.is_dir() {
        return Err(crate::error::RecoverableError::with_hint(
            format!("path '{}' is not a directory", path),
            "Provide an absolute path to an existing directory.",
        )
        .into());
    }
    let root = target.canonicalize().unwrap_or(target);
    let is_member = members.iter().any(|(workspace_root, p)| {
        p.relative_root != std::path::Path::new(".")
            && std::fs::canonicalize(workspace_root.join(&p.relative_root))
                .is_ok_and(|member| member == root)
    });
    if is_member {
        return Err(member_refusal().into());
    }

    // Load it before storing it, so a root that cannot be used is never kept.
    ctx.agent
        .ensure_resident(root.clone())
        .await
        .map_err(|e| crate::agent::caller_root_refusal(&root, e))?;
    ctx.agent
        .set_principal_root(&caller.key, root.clone())
        .await;

    let own = ToolContext {
        agent: ctx.agent.clone(),
        lsp: ctx.lsp.clone(),
        output_buffer: ctx.output_buffer.clone(),
        progress: ctx.progress.clone(),
        peer: ctx.peer.clone(),
        section_coverage: ctx.section_coverage.clone(),
        guide_hints_emitted: ctx.guide_hints_emitted.clone(),
        workspace_override: Some(root.clone()),
    };
    let languages = own
        .agent
        .with_project_at(own.workspace_override.as_deref(), |p| {
            Ok(p.config.project.languages.clone())
        })
        .await
        .unwrap_or_default();
    crate::lsp::prewarm_lsp_background(own.lsp.clone(), root.clone(), &languages);
    let auto_registered = crate::library::auto_register::auto_register_deps(&root, &own).await;
    build_activation_response(&own, HintScenario::Subagent, &auto_registered).await
}

/// Build the activation response JSON for both full-activation and focus-switch paths.
async fn build_activation_response(
    ctx: &ToolContext,
    scenario: HintScenario,
    auto_registered: &[crate::library::auto_register::RegisteredDep],
) -> anyhow::Result<Value> {
    let mut timer = crate::perf::PhaseTimer::start("activation_response");
    let (project_name, project_root_str, project_root_path, languages, memories, security_profile) =
        ctx.agent
            .with_project_at(ctx.workspace_override.as_deref(), |p| {
                let memories = p.memory.list().unwrap_or_default();
                // Only carry the security profile out of the project lock; it is
                // surfaced later only when it departs from the sandboxed default.
                let security_profile = p.config.security.profile;
                Ok((
                    p.config.project.name.clone(),
                    to_forward_slash(&p.root),
                    p.root.clone(),
                    p.config.project.languages.clone(),
                    memories,
                    security_profile,
                ))
            })
            .await?;

    // `p.memory`'s directory depends on which activation path ran: the bare-id
    // focus-switch resolves it through `Workspace::memory_dir_for_project`
    // (`agent/mod.rs`), while `Agent::new` and `load_project_resources` open it
    // project-local via `MemoryStore::open(root)`. Reporting whichever one that
    // happened to be advertised a count the `memory` tool could not always serve —
    // activate said 12, `memory(action="list")` said 0, same project, same instant.
    //
    // Report the union of both layouts, which is the same set
    // `memory(action="list")` now returns, so the two surfaces agree by
    // construction rather than by both paths happening to pick the same directory.
    // docs/issues/archive/2026-07-07-memory-tool-hides-project-memories-after-workspace-activate.md
    let memories = crate::tools::memory::union_with_workspace_memories(ctx, memories).await;

    timer.lap("project_snapshot");

    // has_index probe via Qdrant — best-effort. When the retrieval stack is
    // offline (common in tests), report false rather than erroring out the
    // activation response.
    let has_index = check_has_index_cached(&project_name, &project_root_path).await;
    timer.lap("check_has_index");

    let index = activation_index::activation_index(
        has_index,
        crate::retrieval::index_state::git_sync_status(&project_root_path),
    );

    let subagent = matches!(scenario, HintScenario::Subagent);
    let workspace = ctx
        .agent
        .workspace_summary_at(ctx.workspace_override.as_deref().filter(|_| subagent))
        .await;
    timer.lap("workspace_summary");
    let workspace_json = workspace.as_ref().map(|projects| {
        projects
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "root": p.root,
                    "languages": p.languages,
                    "depends_on": p.depends_on,
                })
            })
            .collect::<Vec<_>>()
    });

    let home_root = ctx.agent.home_root().await;
    // The project the server started with: the one whose memory topics the SessionStart hook
    // listed. A server that started with none had no such list.
    let startup_project = !matches!(scenario, HintScenario::FirstActivation)
        && home_root.as_deref() == Some(project_root_path.as_path());
    let hint = match scenario {
        HintScenario::FirstActivation | HintScenario::ReturnToHome | HintScenario::AlreadyHome => {
            None
        }
        HintScenario::Subagent => Some(
            "Relative paths resolve under project_root; no workspace= \
             needed. The default project did not change."
                .to_string(),
        ),
        HintScenario::SwitchAway => Some({
            let home_str = home_root
                .as_ref()
                .map(|p| to_forward_slash(p))
                .unwrap_or_default();
            if workspace_pin_notice_enabled() {
                workspace_pin_contrast(
                    "Switched project (read-write)",
                    &project_root_str,
                    &home_str,
                )
            } else {
                format!(
                    "Switched project (read-write) — remember to {} when done.",
                    crate::tools::guards::activate_call(&home_str),
                )
            }
        }),
    };

    // Manifest-derived hints, for a project with no `onboarding` memory only: an onboarded
    // project holds this context in its memories.
    let hints =
        crate::mcp_resources::project_hints::probe_project_hints(&project_root_path, &memories);
    timer.lap("probe_project_hints");

    // Legacy sqlite memory db detection — surfaces a one-line migration hint
    // when `.codescout/embeddings/project.db` exists on disk. This file is
    // produced by the pre-Qdrant codescout (`embed::index`); after a
    // successful `codescout migrate-memories` run + manual delete the field
    // drops out of subsequent activations.
    let legacy_db_path = project_root_path.join(".codescout/embeddings/project.db");
    let legacy_db_present = legacy_db_path.exists();

    let short = crate::tools::memory::MemoryListShort::of(&memories);
    let mut result = json!({
        "status": "ok",
        "project": project_name,
        "project_root": project_root_str,
        "languages": languages,
        "index": index,
        "memories": short.top,
        "startup_project": startup_project,
        "moved": if subagent { "this subagent" } else { "every caller" },
    });
    if !short.namespaces.is_empty() {
        result["memory_namespaces"] = json!(short.namespaces);
    }
    if let Some(hint) = hint {
        result["hint"] = json!(hint);
    }
    if !hints.onboarded {
        result["project_hints"] = json!(hints);
    }

    if legacy_db_present {
        result["legacy_semantic_index"] = json!({
            "path": to_forward_slash(&legacy_db_path),
            "hint": "Run `codescout migrate-memories` to port memories to Qdrant, then delete this file.",
        });
    }

    if let Some(ws) = workspace_json {
        result["workspace"] = json!(ws);
    }

    // Activating a linked worktree silently changes TWO things versus the main
    // checkout, in opposite directions, and neither used to say so:
    //
    //   * `.codescout/memories/` IS git-tracked, so the worktree serves its own
    //     commit's memory set — a memory written on main afterwards is simply
    //     absent. Not corruption; git working as specified. But an agent reads
    //     the short list and concludes the fact was never recorded.
    //   * `.codescout/workspace.toml` is NOT tracked (.gitignore), so it is
    //     absent here. Note the precise mechanism: discovery is ALWAYS the
    //     manifest walk — there is no second mode to "fall back" to. What the
    //     missing file removes is `exclude_projects` and `discovery_max_depth`,
    //     so the walk stops pruning. In this repo that alone took the
    //     sub-project count from 2 to 9 (every `tests/fixtures/*`), because the
    //     only non-default setting is `exclude_projects = ["fixtures"]`.
    //
    //     `load_discover_settings` now reads through to the MAIN checkout when
    //     the worktree has no file of its own, so this half no longer diverges
    //     by default — but it still can, when neither location has one. The
    //     three topology states below distinguish those cases; do not collapse
    //     them back into present/absent, which is what made the old hint assert
    //     "ran with defaults" about a walk that had in fact inherited main's.
    //
    // The memory half is now answered by `MemoryReadDirs::inherited` (src/tools/memory/mod.rs): a
    // linked worktree reads the main checkout's memories under its own and writes only its own,
    // so the list above is the union and the notice says so. The topology half is answered by
    // the read-through above. What stays true is that the two checkouts can still differ, which
    // is why this block exists at all.
    // docs/issues/archive/2026-09-24-residual-worktree-memory-resolution-choice.md
    // docs/issues/archive/2026-08-15-worktree-memory-set-and-subproject-topology-diverge.md
    if crate::util::path_security::is_linked_worktree(&project_root_path) {
        let mut notice = json!({
            "main_root": crate::util::path_security::worktree_main_root(&project_root_path)
                .map(|p| to_forward_slash(&p)),
            "memories_are_this_checkouts": format!(
                "{} memory topics are visible here. Those held by THIS worktree come from its own \
                 commit; any topic only the main checkout holds is read through, read-only. A write \
                 forks the topic into THIS worktree and never touches the main checkout.",
                memories.len()
            ),
        });
        let ws_toml = crate::config::workspace::workspace_config_path(&project_root_path);
        let main_has_ws = crate::util::path_security::worktree_main_root(&project_root_path)
            .map(|m| crate::config::workspace::workspace_config_path(&m))
            .is_some_and(|p| p.exists());
        if ws_toml.exists() {
            notice["topology"] = json!("configured");
        } else if main_has_ws {
            notice["topology"] = json!("inherited");
            notice["topology_hint"] = json!(
                "No .codescout/workspace.toml here (it is gitignored, so it does not \
                 travel into a worktree), so sub-project discovery read the MAIN \
                 checkout's settings instead. exclude_projects and \
                 discovery_max_depth match it, and so does the project list."
            );
        } else {
            notice["topology"] = json!("inferred");
            notice["topology_hint"] = json!(
                "Neither this worktree nor its main checkout has a \
                 .codescout/workspace.toml, so sub-project discovery ran with \
                 defaults — no exclude_projects, depth 3. The project list is \
                 auto-detected, not declared."
            );
        }
        result["worktree"] = notice;
    }

    // Surface `security_profile` only when it departs from the sandboxed
    // `default` — `root` disables every path/command gate, which is worth
    // flagging on activation. `shell_enabled` is intentionally omitted: it has
    // defaulted to true for all projects, so reporting it carried no signal.
    if security_profile != crate::util::path_security::SecurityProfile::Default {
        result["security_profile"] = json!(security_profile);
    }

    if !auto_registered.is_empty() {
        let without_source = auto_registered
            .iter()
            .filter(|r| !r.source_available)
            .count();
        result["auto_registered_libs"] = json!({
            "count": auto_registered.len(),
            "without_source": without_source,
        });
    }

    // A repo whose name was never confirmed, or whose name file cannot be read. Named block, not
    // a second `hint`; see `repo_name_note` for what it reads and when it stays silent.
    if let Some((key, note)) = repo_name_note(&project_root_path) {
        result[key] = note;
    }

    timer.finish();
    Ok(result)
}

fn format_activate_project(result: &Value) -> String {
    let name = result["project"].as_str().unwrap_or("?");
    let mem_count = result["memories"].as_array().map(|a| a.len()).unwrap_or(0)
        + result["memory_namespaces"]
            .as_object()
            .map(|m| m.values().filter_map(Value::as_u64).sum::<u64>() as usize)
            .unwrap_or(0);
    let index_status = result["index"]["status"].as_str().unwrap_or("unknown");

    let mut parts = vec![format!(
        "activated · {name} · {mem_count} memories · index: {index_status}"
    )];

    if let Some(moved) = result["moved"].as_str() {
        parts.push(format!("moved: {moved}"));
    }

    if let Some(ws) = result["workspace"].as_array() {
        parts.push(format!("{} workspace projects", ws.len()));
    }

    // A worktree activation is the one case where the memory count and the
    // project count above describe a DIFFERENT tree than the caller may
    // assume. Say so on the summary line, not only in the JSON — the
    // compact form is what most callers actually read.
    if let Some(wt) = result["worktree"].as_object() {
        parts.push(match wt.get("topology").and_then(|v| v.as_str()) {
            Some("inferred") => {
                "linked worktree · memories are this checkout's plus main's (read-only) · topology inferred"
                    .to_string()
            }
            Some("inherited") => {
                "linked worktree · memories are this checkout's plus main's (read-only) · topology inherited from main"
                    .to_string()
            }
            _ => "linked worktree · memories are this checkout's plus main's (read-only)".to_string(),
        });
    }

    if let Some(libs) = result["auto_registered_libs"].as_object() {
        let count = libs.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
        let without = libs
            .get("without_source")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        if without > 0 {
            parts.push(format!(
                "auto-registered {} libs ({} without source)",
                count, without
            ));
        } else {
            parts.push(format!("auto-registered {} libs", count));
        }
    }

    let body = parts.join(" · ");

    // Prepend severity-ordered banners: the legacy-index hint, then the repo name.
    let legacy_banner = if result["legacy_semantic_index"].is_object() {
        Some("⚠ LEGACY INDEX: run `codescout migrate-memories` to port memories to Qdrant.")
    } else {
        None
    };
    // The repo-name banner, when the response carries `repo_name_unconfirmed` or
    // `repo_name_error`. It is the only place a caller on the
    // buffered-overflow path reads the remedy, so the action is spelled out in it.
    let repo_name_banner = if let Some(note) = result["repo_name_unconfirmed"].as_object() {
        let suggested = note.get("suggested").and_then(|v| v.as_str()).unwrap_or("");
        let action = note.get("action").and_then(|v| v.as_str()).unwrap_or("");
        Some(format!(
            "⚠ REPO NAME UNCONFIRMED (suggested `{suggested}`; confirm it with the user, the call writes the committed .codescout/repo.toml): {action}"
        ))
    } else {
        result["repo_name_error"]
            .as_str()
            .map(|e| format!("⚠ REPO NAME UNREADABLE: {e}"))
    };
    let restore_banner = result["workspace_restore_note"]
        .as_str()
        .map(|n| format!("⚠ {n}"));
    let banners = [
        legacy_banner.map(str::to_string),
        repo_name_banner,
        restore_banner,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    let lower_banners = (!banners.is_empty()).then(|| banners.join("\n"));

    if let Some(b) = lower_banners {
        format!("{b}\n{body}")
    } else {
        body
    }
}

/// Build the `index` envelope for a project whose collection HOLDS chunks.
///
/// Split out of `ProjectStatus/call` because this mapping *is* the defect it
/// exists to prevent: the shipped code hardcoded `"up_to_date"` on `chunks > 0`
/// alone — a statement about non-emptiness wearing the name of a statement about
/// currency — and, sitting behind a live Qdrant call, no test could reach it. An
/// index 286 commits behind HEAD reported as up to date
/// (`docs/issues/archive/2026-08-31-workspace-status-claims-up-to-date-without-checking-git-sync.md`).
///
/// **Three states, because three exist.** `git_sync_status` returns `None` when
/// freshness is *indeterminate* — a non-git root, no sidecar, an unreadable HEAD
/// — which is not the same as known-current. The honest word there is `indexed`,
/// the one `build_activation_response` already uses for "a usable index exists";
/// defaulting to the strong claim is how the original went wrong. Note the
/// distance is omitted rather than zeroed in that arm: a `behind_commits: 0` we
/// never measured is indistinguishable from one we did.
///
/// The status vocabulary is `index_state.rs`'s verbatim, so the two surfaces
/// cannot drift apart into different words for one state again.
fn index_envelope(chunks: usize, files: usize, git_sync: Option<Value>) -> Value {
    const DETAILS: &str = "Call codescout index --status for full Qdrant collection details.";

    let mut env = json!({ "files": files, "chunks": chunks });

    let Some(sync) = git_sync else {
        env["status"] = json!("indexed");
        env["hint"] = json!(DETAILS);
        return env;
    };

    // Emit git_sync's own word rather than re-deriving one. `indexed` is the
    // fallback for a shape we do not recognise, never `up_to_date`.
    let status = sync["status"].as_str().unwrap_or("indexed");
    env["status"] = json!(status);
    for key in ["behind_commits", "last_indexed_commit", "head_commit"] {
        if let Some(v) = sync.get(key) {
            env[key] = v.clone();
        }
    }

    // A stale index's hint must name the call that FIXES it. The shipped one
    // named `status`, which only re-reports the staleness.
    env["hint"] = if status == "behind" {
        json!("Index is behind HEAD; run codescout index to catch up.")
    } else {
        json!(DETAILS)
    };
    env
}

fn format_project_status(result: &Value) -> String {
    let root = result["project_root"].as_str().unwrap_or("?");
    let name = std::path::Path::new(root)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(root);
    let status = result["index"]["status"].as_str().unwrap_or("unknown");
    let index_str = match status {
        // `indexed` belongs here, not in the `_` arm: it is a POPULATED state
        // (freshness indeterminate), and falling through would print
        // `index:none` for an index that exists — the same class of false
        // report one layer down in `index_envelope`.
        "up_to_date" | "behind" | "indexed" => {
            let files = result["index"]["files"].as_u64().unwrap_or(0);
            let chunks = result["index"]["chunks"].as_u64().unwrap_or(0);
            format!("index:{files}f/{chunks}c ({status})")
        }
        "running" => {
            let done = result["index"]["done"].as_u64().unwrap_or(0);
            let total = result["index"]["total"].as_u64().unwrap_or(0);
            format!("index:running {done}/{total}")
        }
        _ => "index:none".to_string(),
    };
    format!("status · {name} · {index_str}")
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod route_path_tests;
