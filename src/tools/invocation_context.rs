//! Native MCP identity for this invocation's spawned shells.
//!
//! The observed Codex client sends a shared root `sessionId` and an executing
//! `threadId` in request metadata, and agy sends its conversation and root
//! conversation ids. These are distinct from guide-ledger keys.
//! Scope the owned snapshot to the request future; never mutate process env.

use super::ClientIdentity;
use crate::error::RecoverableError;
use std::future::Future;

#[derive(Debug, Clone, Default)]
pub(crate) struct CodexFields {
    pub session_id: Option<String>,
    pub thread_id: Option<String>,
    pub call_id: Option<String>,
    pub turn_id: Option<String>,
    pub version: Option<String>,
    /// The turn metadata names the calling thread a subagent.
    pub is_subagent: bool,
}

/// The MCP client name Codex reports at `initialize`.
pub(crate) const CODEX_CLIENT_NAME: &str = "codex-mcp-client";
/// The MCP client name agy reports at `initialize`.
const AGY_CLIENT_NAME: &str = "antigravity-client";

/// One native validation policy for command context and stock observations.
/// A nested turn root never substitutes for a missing top-level sessionId.
pub(crate) fn codex_fields(
    meta: Option<&serde_json::Map<String, serde_json::Value>>,
    client: Option<&ClientIdentity>,
) -> Result<Option<CodexFields>, &'static str> {
    let Some(client) = client.filter(|c| c.name == CODEX_CLIENT_NAME) else {
        return Ok(None);
    };
    let empty = serde_json::Map::new();
    let meta = meta.unwrap_or(&empty);
    fn id(
        map: &serde_json::Map<String, serde_json::Value>,
        key: &'static str,
    ) -> Result<Option<String>, &'static str> {
        match map.get(key) {
            None => Ok(None),
            Some(serde_json::Value::String(s))
                if !s.trim().is_empty() && s.len() <= 1024 && !s.chars().any(|c| c < ' ') =>
            {
                Ok(Some(s.clone()))
            }
            _ => Err(key),
        }
    }
    let turn = match meta.get("x-codex-turn-metadata") {
        None => &empty,
        Some(serde_json::Value::Object(map)) => map,
        _ => return Err("x-codex-turn-metadata"),
    };
    let session_id = id(meta, "sessionId")?;
    let thread_id = id(meta, "threadId")?;
    let call_id = id(meta, "callId")?;
    let turn_id = id(meta, "turnId")?;
    let nested_root = id(turn, "session_id")?;
    let nested_thread = id(turn, "thread_id")?;
    let nested_call = id(turn, "call_id")?;
    let nested_turn = id(turn, "turn_id")?;
    for (a, b) in [
        (&session_id, &nested_root),
        (&thread_id, &nested_thread),
        (&call_id, &nested_call),
        (&turn_id, &nested_turn),
    ] {
        if a.as_ref().zip(b.as_ref()).is_some_and(|(a, b)| a != b) {
            return Err("context-conflict");
        }
    }
    let version = client.version.clone();
    if version
        .as_ref()
        .is_some_and(|v| v.trim().is_empty() || v.len() > 1024 || v.chars().any(|c| c < ' '))
    {
        return Err("version");
    }
    Ok(Some(CodexFields {
        session_id,
        thread_id: thread_id.or(nested_thread),
        call_id: call_id.or(nested_call),
        turn_id: turn_id.or(nested_turn),
        version,
        // Measured on codex-cli 0.172.0: `thread_source: "subagent"` beside `parent_thread_id`. Any
        // other value, or none, is no evidence of a subagent.
        is_subagent: turn.get("thread_source").and_then(|v| v.as_str()) == Some("subagent"),
    }))
}

/// The `_meta` keys agy sends on every `tools/call`. It passes no session variable to its MCP
/// servers, so these are the only identity of an agy caller.
const AGY_CONVERSATION_META_KEY: &str = "antigravity.google/conversation_id";
const AGY_ROOT_META_KEY: &str = "antigravity.google/root_conversation_id";

/// The conversation that makes an agy call, and the root conversation it runs under; the two are
/// equal outside a subagent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgyIds {
    pub conversation_id: String,
    pub root_id: String,
}

impl AgyIds {
    /// `None` when an id cannot be a session owner. A missing root key leaves the conversation as
    /// its own root; an unreadable one does not, so a subagent is never read as a root.
    fn read(conversation: &serde_json::Value, root: Option<&serde_json::Value>) -> Option<Self> {
        let id = |value: &serde_json::Value| {
            value
                .as_str()
                .filter(|id| crate::cli::boxes::core::Session::valid_owner_id(id))
                .map(str::to_owned)
        };
        let conversation_id = id(conversation)?;
        let root_id = match root {
            Some(root) => id(root)?,
            None => conversation_id.clone(),
        };
        Some(Self {
            conversation_id,
            root_id,
        })
    }
}

#[derive(Debug)]
pub(crate) enum NativeInvocation {
    Absent,
    /// An agy call; `None` when its ids cannot be read.
    Agy(Option<AgyIds>),
    Codex {
        session_id: String,
        thread_id: Option<String>,
        // Read only by `observations::server`, which builds on Linux alone.
        #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
        call_id: Option<String>,
        #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
        turn_id: Option<String>,
        version: Option<String>,
        is_subagent: bool,
    },
    Invalid(&'static str),
}

impl NativeInvocation {
    pub(crate) fn from_meta(
        meta: Option<&serde_json::Map<String, serde_json::Value>>,
        client: Option<&ClientIdentity>,
    ) -> Self {
        if let Some(conversation) = meta.and_then(|m| m.get(AGY_CONVERSATION_META_KEY)) {
            let root = meta.and_then(|m| m.get(AGY_ROOT_META_KEY));
            return Self::Agy(AgyIds::read(conversation, root));
        }
        match codex_fields(meta, client) {
            Ok(Some(fields)) => match fields.session_id {
                Some(session_id) => Self::Codex {
                    session_id,
                    thread_id: fields.thread_id,
                    call_id: fields.call_id,
                    turn_id: fields.turn_id,
                    version: fields.version,
                    is_subagent: fields.is_subagent,
                },
                None => Self::Absent,
            },
            Ok(None) => Self::Absent,
            Err(field) => Self::Invalid(field),
        }
    }

    fn apply(&self, command: &mut tokio::process::Command) -> anyhow::Result<()> {
        match self {
            Self::Absent => {}
            Self::Agy(ids) => {
                // The server holds the ids of the shell that started agy; the caller is none of
                // those. agy's own shell gets the three agy variables, which
                // `cli::boxes::core::Agy` and `bundled/session_context.py` read.
                for stale in [
                    "CLAUDE_CODE_SESSION_ID",
                    "CODEX_SESSION_ID",
                    "CODEX_THREAD_ID",
                    "CODEX_VERSION",
                    "ANTIGRAVITY_AGENT",
                    "ANTIGRAVITY_CONVERSATION_ID",
                    "ANTIGRAVITY_SOURCE_METADATA",
                ] {
                    command.env_remove(stale);
                }
                if let Some(ids) = ids {
                    let metadata = serde_json::json!({ "rootConversationId": ids.root_id });
                    command
                        .env("ANTIGRAVITY_AGENT", "1")
                        .env("ANTIGRAVITY_CONVERSATION_ID", &ids.conversation_id)
                        .env("ANTIGRAVITY_SOURCE_METADATA", metadata.to_string());
                }
            }
            Self::Invalid(field) => {
                return Err(RecoverableError::with_hint(
                    format!("invalid native Codex {field} in MCP request metadata"),
                    "Use a client that supplies a nonempty native root sessionId and valid threadId.",
                ).into());
            }
            Self::Codex {
                session_id,
                thread_id,
                version,
                ..
            } => {
                command.env("CODEX_SESSION_ID", session_id);
                // Missing per-call child/version detail must not borrow a stale
                // startup value from the long-lived server process.
                command
                    .env_remove("CODEX_THREAD_ID")
                    .env_remove("CODEX_VERSION");
                if let Some(thread_id) = thread_id {
                    command.env("CODEX_THREAD_ID", thread_id);
                }
                if let Some(version) = version {
                    command.env("CODEX_VERSION", version);
                }
            }
        }
        Ok(())
    }
}

tokio::task_local! {
    static INVOCATION: NativeInvocation;
}

impl NativeInvocation {
    /// The root conversation of an agy call, `Some(None)` when its ids do not parse; `None` for
    /// every other caller.
    pub(crate) fn agy_root(&self) -> Option<Option<&str>> {
        match self {
            Self::Agy(ids) => Some(ids.as_ref().map(|ids| ids.root_id.as_str())),
            _ => None,
        }
    }

    /// The MCP client name of a Codex or agy call that its own metadata names a subagent's; `None`
    /// for a root, and for every caller whose metadata does not say.
    fn subagent_client(&self) -> Option<&'static str> {
        match self {
            Self::Codex {
                is_subagent: true, ..
            } => Some(CODEX_CLIENT_NAME),
            Self::Agy(Some(ids)) if ids.conversation_id != ids.root_id => Some(AGY_CLIENT_NAME),
            _ => None,
        }
    }
}

/// [`NativeInvocation::subagent_client`] of the call being served.
pub(crate) fn current_subagent_client() -> Option<&'static str> {
    INVOCATION
        .try_with(NativeInvocation::subagent_client)
        .ok()
        .flatten()
}

/// [`NativeInvocation::agy_root`] of the call being served.
pub(crate) fn current_agy_root() -> Option<Option<String>> {
    INVOCATION
        .try_with(|identity| identity.agy_root().map(|root| root.map(str::to_owned)))
        .ok()
        .flatten()
}

pub(crate) async fn scope<F: Future>(identity: NativeInvocation, future: F) -> F::Output {
    INVOCATION.scope(identity, future).await
}

tokio::task_local! {
    static CLAUDE_SESSION: String;
}

/// The conversation id a spawned shell must see in `CLAUDE_CODE_SESSION_ID`, or `None` to leave
/// the inherited value alone.
///
/// The server process keeps the id it was spawned with. `/clear` mints a new conversation id and
/// keeps the process, so a child that inherits the process environment names the conversation
/// that ended: `codescout box scratch` then looks for a box that the start hook never made, and
/// the commit hooks stamp the old `Session-Id`. `serving` is the principal that makes this call:
/// the conversation id, or `<conversation>/<agent>` for a subagent, which shares its root's box.
///
/// Only a server that Claude Code spawned (`process_id` set) corrects its children. An id that
/// the box CLI would not accept as an owner leaves the inherited value in place.
pub(crate) fn claude_conversation_env(
    process_id: Option<&str>,
    serving: Option<&str>,
) -> Option<String> {
    process_id.filter(|id| !id.is_empty())?;
    let root = serving?.split('/').next()?;
    crate::cli::boxes::core::Session::valid_owner_id(root).then(|| root.to_string())
}

/// Run `future` so that every shell it spawns carries `session` as `CLAUDE_CODE_SESSION_ID`.
/// With `None` the future runs unchanged.
pub(crate) async fn scope_claude_session<F: Future>(
    session: Option<String>,
    future: F,
) -> F::Output {
    match session {
        Some(session) => CLAUDE_SESSION.scope(session, future).await,
        None => future.await,
    }
}

tokio::task_local! {
    static LOCKED_PROJECT_ROOT: std::path::PathBuf;
}

/// Run `future` with `--locked-project` scoped to `root`. With `None` the future runs unchanged.
pub(crate) async fn scope_locked_project<F: Future>(
    root: Option<std::path::PathBuf>,
    future: F,
) -> F::Output {
    match root {
        Some(root) => LOCKED_PROJECT_ROOT.scope(root, future).await,
        None => future.await,
    }
}

/// The active `--locked-project` root for this request, if any.
pub(crate) fn locked_project_root() -> Option<std::path::PathBuf> {
    LOCKED_PROJECT_ROOT.try_with(Clone::clone).ok()
}

/// Whether `path` is allowed to be returned by LSP tools (`symbol_at`, `references`) under
/// `--locked-project`: it must reside inside `locked_root`, have no hidden (`.`-prefixed) path
/// component, and not be gitignored in `locked_root`.
pub(crate) fn path_allowed_in_locked_root(
    locked_root: &std::path::Path,
    path: &std::path::Path,
) -> bool {
    let canon_root =
        std::fs::canonicalize(locked_root).unwrap_or_else(|_| locked_root.to_path_buf());
    let canon_path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let Ok(rel) = canon_path.strip_prefix(&canon_root) else {
        return false;
    };
    for comp in rel.components() {
        match comp {
            std::path::Component::ParentDir => return false,
            std::path::Component::Normal(name) if name.to_string_lossy().starts_with('.') => {
                return false;
            }
            _ => {}
        }
    }
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(&canon_root)
        .arg("check-ignore")
        .arg("-q")
        .arg("--")
        .arg(rel);
    for var in crate::util::git_env::GIT_REDIRECTING_ENV {
        cmd.env_remove(var);
    }
    !cmd.status().is_ok_and(|s| s.success())
}

/// Apply only to this command. Background commands capture their environment
/// before their supervisor task is spawned; the request scope is never shared.
///
/// The link directory goes on `PATH` before the provenance step, because a trusted formatter
/// command has its environment rebuilt there and keeps the sanitised `PATH` it sets.
///
/// The request's native identity goes last of the two identity steps: an agy call removes
/// `CLAUDE_CODE_SESSION_ID`, which the Claude step would otherwise set back.
pub(crate) fn apply_to_shell(command: &mut tokio::process::Command) -> anyhow::Result<()> {
    let _ = CLAUDE_SESSION.try_with(|session| command.env("CLAUDE_CODE_SESSION_ID", session));
    INVOCATION
        .try_with(|identity| identity.apply(command))
        .unwrap_or(Ok(()))?;
    put_on_path(command, super::self_path::link_dir());
    super::provenance_fence_context::apply_to_shell(command)
}

/// Put `dir` first on the command's `PATH`. A command whose `PATH` was removed or never set gets
/// the process `PATH` (with the link directory first), when the process has one. With no `dir`,
/// the command is unchanged.
fn put_on_path(command: &mut tokio::process::Command, dir: Option<&std::path::Path>) {
    put_on_path_with(command, dir, std::env::var_os("PATH"));
}

/// [`put_on_path`] with the process `PATH` passed in.
fn put_on_path_with(
    command: &mut tokio::process::Command,
    dir: Option<&std::path::Path>,
    process_path: Option<std::ffi::OsString>,
) {
    let Some(dir) = dir else {
        return;
    };
    let own = command
        .as_std()
        .get_envs()
        .find(|(key, _)| *key == std::ffi::OsStr::new("PATH"))
        .and_then(|(_, value)| value.map(std::ffi::OsStr::to_owned));
    let Some(current) = own.or(process_path) else {
        // No `PATH` to put the directory in front of. A `PATH` of the link directory alone would
        // hide `sh`, which the shell spawn looks up through the child's `PATH`.
        return;
    };
    command.env("PATH", super::self_path::path_with(dir, Some(&current)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn native_context_clears_stale_optional_command_environment() {
        use std::ffi::OsStr;
        let mut command = tokio::process::Command::new("unused");
        command
            .env("CODEX_SESSION_ID", "stale-root")
            .env("CODEX_THREAD_ID", "stale-child")
            .env("CODEX_VERSION", "stale-version");
        scope(
            NativeInvocation::Codex {
                session_id: "actual-root".to_owned(),
                thread_id: None,
                version: None,
                call_id: None,
                turn_id: None,
                is_subagent: false,
            },
            async {
                apply_to_shell(&mut command).unwrap();
            },
        )
        .await;
        let environment: std::collections::BTreeMap<_, _> = command.as_std().get_envs().collect();
        assert_eq!(
            environment[OsStr::new("CODEX_SESSION_ID")],
            Some(OsStr::new("actual-root"))
        );
        assert_eq!(environment[OsStr::new("CODEX_THREAD_ID")], None);
        assert_eq!(environment[OsStr::new("CODEX_VERSION")], None);
    }

    fn session_env(command: &tokio::process::Command) -> Option<Option<String>> {
        command
            .as_std()
            .get_envs()
            .find(|(key, _)| *key == std::ffi::OsStr::new("CLAUDE_CODE_SESSION_ID"))
            .map(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
    }

    /// `/clear` mints a new conversation id and keeps the server process, so a child that
    /// inherits the process environment names the conversation that ended.
    #[tokio::test]
    async fn a_shell_gets_the_serving_conversation_not_the_spawn_id() {
        let mut command = tokio::process::Command::new("unused");
        let id = claude_conversation_env(Some("spawn-id"), Some("new-conv"));
        scope_claude_session(id, async { apply_to_shell(&mut command).unwrap() }).await;
        assert_eq!(
            session_env(&command),
            Some(Some("new-conv".to_string())),
            "the child must carry the serving conversation"
        );
    }

    #[tokio::test]
    async fn a_subagent_shell_gets_its_root_conversation() {
        let mut command = tokio::process::Command::new("unused");
        let id = claude_conversation_env(Some("spawn-id"), Some("conv-9/agent-3"));
        scope_claude_session(id, async { apply_to_shell(&mut command).unwrap() }).await;
        assert_eq!(session_env(&command), Some(Some("conv-9".to_string())));
    }

    #[tokio::test]
    async fn outside_a_scope_the_shell_keeps_the_inherited_environment() {
        let mut command = tokio::process::Command::new("unused");
        apply_to_shell(&mut command).unwrap();
        assert_eq!(
            session_env(&command),
            None,
            "nothing is set outside a scope"
        );
    }

    /// The shell of one call that carries `pairs` as `_meta`, under a server that inherited a
    /// Claude conversation and the Codex and agy variables of the shell that started it.
    async fn shell_of_call(pairs: &[(&str, serde_json::Value)]) -> tokio::process::Command {
        let meta: serde_json::Map<String, serde_json::Value> = pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect();
        let identity = NativeInvocation::from_meta(Some(&meta), None);
        let mut command = tokio::process::Command::new("unused");
        for stale in [
            "CODEX_SESSION_ID",
            "CODEX_THREAD_ID",
            "CODEX_VERSION",
            "ANTIGRAVITY_AGENT",
            "ANTIGRAVITY_CONVERSATION_ID",
            "ANTIGRAVITY_SOURCE_METADATA",
        ] {
            command.env(stale, "stale");
        }
        let claude = claude_conversation_env(Some("claude-shell"), Some("claude-shell"));
        scope_claude_session(
            claude,
            scope(identity, async { apply_to_shell(&mut command).unwrap() }),
        )
        .await;
        command
    }

    fn var(command: &tokio::process::Command, name: &str) -> Option<String> {
        command
            .as_std()
            .get_envs()
            .find(|(key, _)| *key == std::ffi::OsStr::new(name))
            .and_then(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
    }

    /// What `codescout box` reads from the shell's agy variables.
    fn agy_of(command: &tokio::process::Command) -> crate::cli::boxes::core::Agy {
        crate::cli::boxes::core::Agy::from_vars(
            var(command, "ANTIGRAVITY_AGENT"),
            var(command, "ANTIGRAVITY_CONVERSATION_ID"),
            var(command, "ANTIGRAVITY_SOURCE_METADATA"),
        )
    }

    // agy 1.6.1 sends these two keys on every `tools/call` (wire capture, 2026-12-22).
    // mutation: the meta is not read; an inherited id stays in the shell; the child's id is taken
    // for the root; the Claude override runs after the agy variables.
    #[tokio::test]
    async fn an_agy_call_gives_its_shell_the_agy_conversation_and_no_inherited_one() {
        use crate::cli::boxes::core::Agy;
        let command = shell_of_call(&[
            ("antigravity.google/conversation_id", "child-1".into()),
            ("antigravity.google/root_conversation_id", "root-1".into()),
        ])
        .await;
        assert_eq!(
            var(&command, "ANTIGRAVITY_CONVERSATION_ID").as_deref(),
            Some("child-1")
        );
        assert_eq!(agy_of(&command), Agy::Root("root-1".to_string()));
        for name in [
            "CLAUDE_CODE_SESSION_ID",
            "CODEX_SESSION_ID",
            "CODEX_THREAD_ID",
            "CODEX_VERSION",
        ] {
            assert_eq!(var(&command, name), None, "{name}");
        }

        // Without a root key the conversation is its own root.
        let command =
            shell_of_call(&[("antigravity.google/conversation_id", "solo-1".into())]).await;
        assert_eq!(agy_of(&command), Agy::Root("solo-1".to_string()));
    }

    // An agy call whose ids cannot be read is still an agy call: no session is better than the
    // one of the shell that started agy.
    // mutation: an unreadable id is read as "not agy", or a bad root falls back to the child.
    #[tokio::test]
    async fn an_unreadable_agy_id_leaves_the_shell_with_no_session() {
        for pairs in [
            &[("antigravity.google/conversation_id", serde_json::json!(7))][..],
            &[("antigravity.google/conversation_id", "a b".into())],
            &[
                ("antigravity.google/conversation_id", "child-1".into()),
                ("antigravity.google/root_conversation_id", "".into()),
            ],
        ] {
            let command = shell_of_call(pairs).await;
            for name in [
                "CLAUDE_CODE_SESSION_ID",
                "CODEX_SESSION_ID",
                "ANTIGRAVITY_AGENT",
                "ANTIGRAVITY_CONVERSATION_ID",
                "ANTIGRAVITY_SOURCE_METADATA",
            ] {
                assert_eq!(var(&command, name), None, "{name}: {pairs:?}");
            }
        }
    }

    // A doc or memory write stamps its author while the call is served: in an agy call that is the
    // agy root, never an id of the server's environment.
    // mutation: `resolve_actor` reads the environment in an agy call.
    #[tokio::test]
    async fn the_actor_of_an_agy_call_is_its_agy_root() {
        for (root, actor) in [
            (serde_json::json!("agy-root"), "codescout:agy-root"),
            (serde_json::json!(""), "codescout:anonymous"),
        ] {
            let meta = serde_json::json!({
                "antigravity.google/conversation_id": "agy-child",
                "antigravity.google/root_conversation_id": root,
            });
            let identity = NativeInvocation::from_meta(meta.as_object(), None);
            let got = scope(identity, async { crate::session_key::resolve_actor() }).await;
            assert_eq!(got, actor);
        }
    }

    /// Only metadata that says so names a subagent. A thread id that differs from the session id, a
    /// missing root and an unreadable id are not such a statement.
    #[tokio::test]
    async fn only_a_native_call_that_says_so_is_a_subagents() {
        let codex = ClientIdentity {
            name: CODEX_CLIENT_NAME.to_string(),
            version: None,
        };
        let codex_meta = |source: serde_json::Value| {
            serde_json::json!({
                "sessionId": "root",
                "threadId": "thread",
                "x-codex-turn-metadata": { "thread_source": source },
            })
        };
        let agy_meta = |root: serde_json::Value| {
            serde_json::json!({
                "antigravity.google/conversation_id": "conversation",
                "antigravity.google/root_conversation_id": root,
            })
        };
        for (meta, client, expected) in [
            (
                codex_meta("subagent".into()),
                Some(&codex),
                Some(CODEX_CLIENT_NAME),
            ),
            (codex_meta("user".into()), Some(&codex), None),
            (codex_meta(true.into()), Some(&codex), None),
            (
                serde_json::json!({ "sessionId": "root", "threadId": "thread" }),
                Some(&codex),
                None,
            ),
            // The Codex keys from another client say nothing.
            (codex_meta("subagent".into()), None, None),
            (agy_meta("root".into()), None, Some(AGY_CLIENT_NAME)),
            (agy_meta("conversation".into()), None, None),
            (agy_meta("".into()), None, None),
            (
                serde_json::json!({ "antigravity.google/conversation_id": "conversation" }),
                None,
                None,
            ),
            (serde_json::json!({}), None, None),
        ] {
            let identity = NativeInvocation::from_meta(meta.as_object(), client);
            let got = scope(identity, async { current_subagent_client() }).await;
            assert_eq!(got, expected, "{meta}");
        }
        assert_eq!(current_subagent_client(), None, "outside a call");
    }

    #[tokio::test]
    async fn a_call_without_agy_meta_keeps_its_claude_conversation() {
        let command = shell_of_call(&[("claudecode/toolUseId", "toolu_1".into())]).await;
        assert_eq!(
            var(&command, "CLAUDE_CODE_SESSION_ID").as_deref(),
            Some("claude-shell")
        );
        assert_eq!(var(&command, "ANTIGRAVITY_AGENT").as_deref(), Some("stale"));
    }

    #[test]
    fn only_a_claude_server_with_a_valid_conversation_overrides() {
        // No Claude id in the process: Codex, a script, or a test. Nothing to correct.
        assert_eq!(claude_conversation_env(None, Some("conv")), None);
        assert_eq!(claude_conversation_env(Some(""), Some("conv")), None);
        // Nobody identifies the caller.
        assert_eq!(claude_conversation_env(Some("spawn"), None), None);
        // An id the box CLI would not accept as an owner: leave the inherited one.
        for bad in [
            "", "/agent", "-lead", "a b", "a;b", "_codex-x", "a\nb", "../x",
        ] {
            assert_eq!(
                claude_conversation_env(Some("spawn"), Some(bad)),
                None,
                "{bad:?}"
            );
        }
        assert_eq!(
            claude_conversation_env(Some("spawn"), Some("0a1b-2c")),
            Some("0a1b-2c".to_string())
        );
    }

    #[test]
    fn native_context_rejects_duplicated_identity_conflicts_and_bounds() {
        let client = ClientIdentity {
            name: "codex-mcp-client".into(),
            version: Some("0.167.0".into()),
        };
        for meta in [
            serde_json::json!({"sessionId":"root","x-codex-turn-metadata":{"session_id":"different"}}),
            serde_json::json!({"sessionId":"root","threadId":"child-a","x-codex-turn-metadata":{"thread_id":"child-b"}}),
            serde_json::json!({"sessionId":"root","callId":7}),
            serde_json::json!({"sessionId":"root","turnId":"a","x-codex-turn-metadata":{"turn_id":"b"}}),
            serde_json::json!({"sessionId":"x".repeat(1025)}),
        ] {
            assert!(
                matches!(
                    NativeInvocation::from_meta(meta.as_object(), Some(&client)),
                    NativeInvocation::Invalid(_)
                ),
                "{meta}"
            );
        }
    }
    /// The `PATH` the command will start with, when it carries an explicit entry for it.
    fn command_path(command: &tokio::process::Command) -> Option<std::ffi::OsString> {
        command
            .as_std()
            .get_envs()
            .find(|(key, _)| *key == std::ffi::OsStr::new("PATH"))
            .and_then(|(_, value)| value.map(std::ffi::OsStr::to_owned))
    }

    fn split(path: &std::ffi::OsStr) -> Vec<std::path::PathBuf> {
        std::env::split_paths(path).collect()
    }

    // This test goes through the real `link_dir()`, so it writes one link directory under the
    // user's cache directory, named by a hash of the test binary's path. That write is atomic and
    // idempotent, and no test reads or sets an environment variable, so there is no race to
    // isolate (docs/conventions/test-env-isolation.md). The injected-directory tests below cover
    // the rest of the logic without touching the cache.
    #[cfg(unix)]
    #[test]
    fn apply_to_shell_puts_the_self_link_dir_first_on_path() {
        let mut command = tokio::process::Command::new("unused");
        command.env("PATH", "/own/one:/own/two");
        apply_to_shell(&mut command).unwrap();
        let path = command_path(&command).expect("PATH is set on the command");
        let entries = split(&path);
        let exe = crate::util::self_exe::self_exe().unwrap();
        assert_eq!(
            std::fs::canonicalize(entries[0].join("codescout")).unwrap(),
            std::fs::canonicalize(exe).unwrap()
        );
        assert_eq!(
            entries[1..],
            [
                std::path::PathBuf::from("/own/one"),
                std::path::PathBuf::from("/own/two")
            ]
        );
    }

    #[test]
    fn the_link_dir_goes_before_the_commands_own_path() {
        let mut command = tokio::process::Command::new("unused");
        command.env("PATH", "/own/one");
        put_on_path(&mut command, Some(std::path::Path::new("/self/bin")));
        let path = command_path(&command).unwrap();
        assert_eq!(
            split(&path),
            [
                std::path::PathBuf::from("/self/bin"),
                std::path::PathBuf::from("/own/one")
            ]
        );
    }

    #[test]
    fn a_command_without_its_own_path_gets_the_process_path_after_the_link_dir() {
        let process_path = std::env::join_paths(["/proc/one", "/proc/two"]).unwrap();
        for remove in [false, true] {
            let mut command = tokio::process::Command::new("unused");
            if remove {
                command.env_remove("PATH");
            }
            put_on_path_with(
                &mut command,
                Some(std::path::Path::new("/self/bin")),
                Some(process_path.clone()),
            );
            let path = command_path(&command).unwrap();
            assert_eq!(
                split(&path),
                [
                    std::path::PathBuf::from("/self/bin"),
                    std::path::PathBuf::from("/proc/one"),
                    std::path::PathBuf::from("/proc/two")
                ],
                "remove={remove}"
            );
        }
    }

    /// With no `PATH` anywhere, a child's `sh` is found by the exec search's own default. A `PATH`
    /// of just the link directory would hide `sh`, so the command keeps no `PATH` entry.
    #[test]
    fn no_path_anywhere_leaves_the_command_without_a_path_entry() {
        let dir = std::path::Path::new("/self/bin");
        let mut never_set = tokio::process::Command::new("unused");
        put_on_path_with(&mut never_set, Some(dir), None);
        assert!(
            never_set
                .as_std()
                .get_envs()
                .all(|(key, _)| key != std::ffi::OsStr::new("PATH")),
            "{:?}",
            never_set.as_std().get_envs().collect::<Vec<_>>()
        );

        let mut removed = tokio::process::Command::new("unused");
        removed.env_remove("PATH");
        put_on_path_with(&mut removed, Some(dir), None);
        assert_eq!(command_path(&removed), None);
    }

    #[test]
    fn no_link_dir_leaves_the_command_environment_alone() {
        let mut command = tokio::process::Command::new("unused");
        put_on_path(&mut command, None);
        assert_eq!(command_path(&command), None);
        command.env("PATH", "/own/one");
        put_on_path(&mut command, None);
        assert_eq!(command_path(&command), Some("/own/one".into()));
    }
}
