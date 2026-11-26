//! Guard functions and utility predicates used across tools.

use super::types::{RecoverableError, ToolContext};

/// The `workspace(action='activate', …)` call the worktree write guard prescribes, aimed at
/// `root` — the main repo.
///
/// The **path argument** is the part that once drifted: the guard named `list[0]`, a
/// worktree the filesystem chose, instead of `root` (`fc6f5bb7`). Single-sourcing the call
/// means a second site cannot prescribe a different tree.
///
/// docs/issues/archive/2026-09-30-the-worktree-read-notice-still-names-list-0-as-the-tree-to-activate.md
pub(crate) fn activate_main_repo_call(root: &std::path::Path) -> String {
    activate_call(&root.display().to_string())
}

/// `workspace(action='activate', path=<path>)` as a call a caller can paste: `path` is written as a
/// JSON string literal ([`crate::util::text::json_quote`]), not between two raw quotes, so a `"` or
/// `\` in a directory name (or a Windows separator) reads back as the path it names.
pub(crate) fn activate_call(path: &str) -> String {
    format!(
        "workspace(action='activate', path={})",
        crate::util::text::json_quote(path)
    )
}

/// Block write operations when git worktrees exist but the agent hasn't
/// explicitly called `activate_project` to confirm which project to write to.
///
/// Returns `Ok(())` when writes are allowed:
/// - The call carries a `workspace=` pin, which names the target outright
/// - Agent chose this project during the session via `activate_project`
/// - No git worktrees exist (no ambiguity)
///
/// Returns `RecoverableError` when writes should be blocked:
/// - Worktrees exist AND the project was only resolved at startup, never chosen
///
/// Gates on [`Agent::is_project_chosen_this_session`], not
/// `is_project_explicitly_activated` — the latter is also true for the
/// `current_dir()` fallback in `run_server`, which fires in essentially every
/// session and is a default, not a choice. See BUG
/// docs/issues/archive/2026-08-16-worktree-write-guard-is-dead-code-in-production.md.
pub async fn guard_worktree_write(ctx: &ToolContext) -> anyhow::Result<()> {
    // A `workspace=` pin IS the answer to the question this guard asks. It also
    // resolves it more narrowly than `activate` does: the pin is per-call, so it
    // cannot be flipped mid-task by a peer or subagent the way the process-wide
    // session flag can (which is why `get_guide("workspace-state")` prescribes
    // pinning in preference to re-activating). Refusing a pinned write left the
    // caller who took that advice with no satisfiable remedy but the one the
    // docs warn against.
    //
    // Safe because the pin decides where the bytes land, not just what the
    // refusal message says: `resolve_write_or_capture` derives root, security
    // config and session write roots through `*_for(ctx.workspace_override)`,
    // and `call_tool_inner` acquires the PINNED project's write/file lock and
    // gates `check_tool_access` on the pinned security config. The pin cannot be
    // smuggled in either: `Server::build_context` is the only production
    // constructor of `ToolContext`, it sets this field solely from that call's
    // own `workspace` argument, and peer dispatch strips it
    // (`peer_tool_call_ignores_smuggled_workspace_override`).
    //
    // Checked first because it is the cheap test and does not await.
    // docs/issues/archive/2026-09-02-the-write-guard-refuses-a-correctly-pinned-call.md
    if ctx.workspace_override.is_some() {
        return Ok(());
    }
    if ctx.agent.is_project_chosen_this_session().await {
        return Ok(());
    }
    let root = ctx
        .agent
        .require_project_root_for(ctx.workspace_override.as_deref())
        .await?;
    let worktrees = crate::util::path_security::list_git_worktrees(&root);
    if worktrees.is_empty() {
        return Ok(());
    }
    let wt_list: Vec<String> = worktrees.iter().map(|p| p.display().to_string()).collect();
    // Lead with `root`, and name NO worktree. `list_git_worktrees` pushes in
    // `read_dir` order with no sort, so `wt_list[0]` here prescribed a path the
    // FILESYSTEM chose — on a shared checkout that is another session's
    // mutation-probe worktree, and activating it makes that tree THIS session's
    // home project, so writes land in the wrong checkout and mint worktree-scoped
    // catalog rows under `id = sha256(abs_path)`. The full list is already in the
    // message above for a caller who genuinely wants one of them.
    //
    // The per-call pin is named because this guard already honours it at the top,
    // and `get_guide("workspace-state")` prescribes pinning in preference to
    // re-activating — activation is process-wide and a peer or subagent can flip
    // it mid-task, which the pin cannot.
    // docs/issues/archive/2026-09-18-the-worktree-write-block-names-an-arbitrary-worktree-as-the-remedy.md
    let hint = format!(
        "Call {} to write to the main repo, or pass \
         workspace=\"<abs path>\" on this call to pin a single write without changing the \
         session. To write to a linked worktree instead, activate the one you mean from the \
         list above.",
        activate_main_repo_call(&root)
    );
    Err(RecoverableError::with_hint(
        format!(
            "Write blocked: git worktrees detected but workspace(action='activate') has not been called. \
             Worktrees: [{}]",
            wt_list.join(", ")
        ),
        hint,
    )
    .into())
}

/// Canonicalize `path` through its deepest existing ancestor, keeping missing
/// descendants verbatim. `None` when a `..` survives (cannot be judged).
fn resolve_target(path: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut below = Vec::new();
    let mut cur = path;
    loop {
        if let Ok(canon) = std::fs::canonicalize(cur) {
            let out = below.iter().rev().fold(canon, |acc, c| acc.join(c));
            return Some(out);
        }
        let up = cur.parent()?;
        match cur.components().next_back()? {
            std::path::Component::Normal(n) => below.push(n.to_os_string()),
            _ => return None,
        }
        cur = up;
    }
}

/// The filesystem entry changed by a write decision.
#[derive(Clone, Copy)]
pub enum WorktreeWriteTarget {
    /// Atomic file writes replace this entry, including a leaf symlink.
    File,
    /// Directory approval follows the directory itself, including a leaf symlink.
    Directory,
}

/// Target-aware variant of [`guard_worktree_write`] for `create_file`,
/// `edit_file` and `approve_write`. A target that resolves outside the active
/// project, its linked worktrees and its workspace members is not a project
/// selection question, so it proceeds to the normal write authorization.
/// Anything missing, unparseable or unresolved keeps the project guard.
pub async fn guard_worktree_write_for_target(
    ctx: &ToolContext,
    input: &serde_json::Value,
    kind: WorktreeWriteTarget,
) -> anyhow::Result<()> {
    if ctx.workspace_override.is_some() || ctx.agent.is_project_chosen_this_session().await {
        return Ok(());
    }
    // A held write is replayed as `path="@ack_…"`. That spelling resolves nowhere, so judge the
    // write the handle stands for. A handle that stands for none is judged as it is spelled.
    let held = input
        .get("path")
        .and_then(|v| v.as_str())
        .filter(|p| crate::tools::output_buffer::looks_like_ack_handle(p))
        .and_then(|p| ctx.output_buffer.get_pending_write(p))
        .map(|pending| pending.input);
    if target_outside_known_projects(ctx, held.as_ref().unwrap_or(input), kind).await {
        return Ok(());
    }
    guard_worktree_write(ctx).await
}

async fn target_outside_known_projects(
    ctx: &ToolContext,
    input: &serde_json::Value,
    kind: WorktreeWriteTarget,
) -> bool {
    let Some(raw) = input.get("path").and_then(|v| v.as_str()) else {
        return false;
    };
    if raw.is_empty() || raw.contains('\0') {
        return false;
    }
    let Ok(root) = ctx.agent.require_project_root_for(None).await else {
        return false;
    };
    let raw_path = std::path::Path::new(raw);
    let joined = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        root.join(raw_path)
    };
    let target = match kind {
        WorktreeWriteTarget::File => joined
            .parent()
            .zip(joined.file_name())
            .and_then(|(parent, name)| resolve_target(parent).map(|resolved| resolved.join(name))),
        WorktreeWriteTarget::Directory => resolve_target(&joined),
    };
    let Some(target) = target else {
        return false;
    };
    let mut roots = vec![root.clone()];
    roots.extend(crate::util::path_security::list_git_worktrees(&root));
    for p in ctx.agent.discovered_projects().await {
        roots.push(root.join(&p.relative_root));
    }
    for r in roots {
        // Compare both the literal and the resolved spelling of each root.
        if target.starts_with(&r) {
            return false;
        }
        match resolve_target(&r) {
            Some(c) if target.starts_with(&c) => return false,
            Some(_) => {}
            None => return false,
        }
    }
    true
}

/// Returns true if the input looks like it was intended as a regex pattern
/// rather than a plain symbol name or literal text.
// Used by symbols and search_pattern.
pub(crate) fn is_regex_like(s: &str) -> bool {
    // Alternation: `foo|bar` but not `|leading` or `trailing|`
    if s.contains('|') {
        let parts: Vec<&str> = s.split('|').collect();
        if parts.iter().filter(|p| !p.is_empty()).count() >= 2 {
            return true;
        }
    }
    // Quantified wildcard: .* .+ .?
    if s.contains(".*") || s.contains(".+") || s.contains(".?") {
        return true;
    }
    // Anchors
    if s.starts_with('^') || s.ends_with('$') {
        return true;
    }
    // Character class with range: [A-Z] but not [u8]
    // Note: only inspects the first [...] pair in the string.
    if let Some(open) = s.find('[') {
        if let Some(close) = s[open..].find(']') {
            let inside = &s[open + 1..open + close];
            if inside.contains('-') && inside.len() > 2 {
                return true;
            }
        }
    }
    // Regex escape sequences
    if s.contains(r"\b") || s.contains(r"\w") || s.contains(r"\d") || s.contains(r"\s") {
        return true;
    }
    // Grouping: ( followed by )
    if let Some(open) = s.find('(') {
        if s[open..].contains(')') {
            return true;
        }
    }
    false
}
