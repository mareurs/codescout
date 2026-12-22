//! Conversation-identity resolution for the guide ledger.
//!
//! Deliberately free of I/O and `std::env`: the resolution ORDER is the part
//! worth testing, and tests must never mutate `environ` (see `ServerEnv`).

/// Which link produced the id. Carried for logging, not behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySource {
    /// `CODESCOUT_SESSION_ID` — the operator asserting an identity.
    Explicit,
    /// A known harness variable, e.g. `CLAUDE_CODE_SESSION_ID`.
    Harness,
}

/// A conversation identity, or the documented absence of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionKey {
    /// Tier 1: persist the ledger under `id`.
    Keyed { id: String, source: KeySource },
    /// Tier 2: no identity exists. In-process only, bounded by an idle TTL.
    Anonymous,
}

impl SessionKey {
    /// The id to key storage by, if any.
    pub fn id(&self) -> Option<&str> {
        match self {
            SessionKey::Keyed { id, .. } => Some(id),
            SessionKey::Anonymous => None,
        }
    }
}

/// Harness variables probed, in order. Extend by adding one entry; nothing else
/// in the chain changes. Probed unconditionally — never gated on `clientInfo`.
pub const HARNESS_SESSION_VARS: &[&str] = &["CLAUDE_CODE_SESSION_ID"];

/// `_meta` keys probed, in order, for a per-request conversation identity.
///
/// A LIST rather than one key, for exactly the reason [`HARNESS_SESSION_VARS`]
/// is one: there is no reserved key to standardise on. `Mcp-Client-Session-Id`
/// via `params._meta` (modelcontextprotocol PR #2822) was closed for lacking
/// compelling use cases and redirected to `transports-wg#36`, so every sender
/// that exists is vendor-namespaced and an eventual standard key is one more
/// entry here rather than a replacement for this one. Extend by adding an
/// entry; nothing else in the chain changes.
///
/// **Two keys are deliberately NOT probed, both measured finer than a
/// conversation.** Note what this means: the list has no senders, but `_meta`
/// itself is populated in the wild.
///
/// - `claudecode/toolUseId` — Claude Code 2.1.270 sends it on EVERY `tools/call`,
///   beside `progressToken`. Identifies one tool call.
/// - `x-codex-turn-metadata` — Codex CLI (PR #15190, 2026-03-19). Identifies one
///   turn.
///
/// Keying the ledger on either would re-arm every topic on every call or every
/// turn — the over-delivery this ledger exists to prevent. A granularity
/// mismatch is worse than probing nothing, not a near-miss worth taking; both
/// are pinned in `no_sub_conversation_key_is_ever_probed`. Observed on the wire
/// 2026-09-13 against Claude Code 2.1.270 and Pi 0.85.1.
pub const CONVERSATION_META_KEYS: &[&str] = &["dev.codescout.mcp/conversationId"];

/// First non-empty wins: explicit, then each harness var in order, then
/// `Anonymous`. Values are trimmed; whitespace-only counts as absent.
pub fn resolve<I>(explicit: Option<String>, harness: I) -> SessionKey
where
    I: IntoIterator<Item = (&'static str, String)>,
{
    fn clean(v: String) -> Option<String> {
        let t = v.trim();
        (!t.is_empty()).then(|| t.to_string())
    }

    if let Some(id) = explicit.and_then(clean) {
        return SessionKey::Keyed {
            id,
            source: KeySource::Explicit,
        };
    }
    for (_name, value) in harness {
        if let Some(id) = clean(value) {
            return SessionKey::Keyed {
                id,
                source: KeySource::Harness,
            };
        }
    }
    SessionKey::Anonymous
}

/// The harness identity variables of a process whose environment `var` reads, in probe order.
///
/// An agy shell ([`Agy`](crate::cli::boxes::core::Agy)) answers alone, with its root
/// conversation or, when that cannot be read, with nothing: agy leaves it the
/// `CLAUDE_CODE_SESSION_ID` of the shell that started agy. Otherwise the
/// [`HARNESS_SESSION_VARS`] that are set.
pub(crate) fn harness_ids(var: impl Fn(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    use crate::cli::boxes::core::Agy;
    let agy = Agy::from_vars(
        var("ANTIGRAVITY_AGENT"),
        var("ANTIGRAVITY_CONVERSATION_ID"),
        var("ANTIGRAVITY_SOURCE_METADATA"),
    );
    match agy {
        Agy::Root(id) => vec![("ANTIGRAVITY_CONVERSATION_ID", id)],
        Agy::Unreadable => Vec::new(),
        Agy::Absent => HARNESS_SESSION_VARS
            .iter()
            .filter_map(|name| var(name).map(|value| (*name, value)))
            .collect(),
    }
}

/// The harness ids of a caller. An agy call names itself in `_meta`
/// (`NativeInvocation::agy_root`), so the ids in this server's environment are another
/// session's; any other caller has the [`harness_ids`] of the environment.
pub(crate) fn caller_ids(agy: Option<Option<&str>>) -> Vec<(&'static str, String)> {
    match agy {
        Some(root) => root
            .map(|id| ("ANTIGRAVITY_CONVERSATION_ID", id.to_string()))
            .into_iter()
            .collect(),
        None => harness_ids(|name| std::env::var(name).ok()),
    }
}

/// The session a CLI process works for, from [`harness_ids`] of its own environment; `None`
/// outside a harness session.
pub(crate) fn harness_session_id() -> Option<String> {
    let harness = harness_ids(|name| std::env::var(name).ok());
    resolve(None, harness).id().map(str::to_string)
}

/// "codescout:<session-id>" for an identified connection, "codescout:anonymous"
/// for a codescout connection with no harness id. NEVER returns "unknown" —
/// 'unknown' is reserved for writers that did not identify themselves at all
/// (foreign processes), and the distinction is the forensic value.
pub(crate) fn resolve_actor() -> String {
    let agy = crate::tools::invocation_context::current_agy_root();
    let key = resolve(
        std::env::var("CODESCOUT_SESSION_ID").ok(),
        caller_ids(agy.as_ref().map(Option::as_deref)),
    );
    match key.id() {
        Some(id) => format!("codescout:{id}"),
        None => "codescout:anonymous".to_string(),
    }
}

/// The conversation id a client asserted on this request's `_meta`, if any.
/// First non-empty key in [`CONVERSATION_META_KEYS`] wins, matching
/// [`resolve`]'s rule for the env chain.
///
/// `None` covers every "the client said nothing" shape — absent `_meta`, absent
/// key, a non-string value, or whitespace — and none of them is an error: a
/// client that sends nothing must behave exactly as it does today.
///
/// **No client populates these keys yet — and the precise claim matters, because
/// the shorter one is false.** `_meta` IS populated: Claude Code sends
/// `claudecode/toolUseId` and `progressToken` on every call; Codex CLI sends turn
/// metadata; Pi sends no `_meta` at all; agy sends its conversation ids under its
/// own keys, which `tools::invocation_context` reads as the call's native root.
/// Claude Code sends no CONVERSATION-scoped identifier. (Claude Code issue #76391
/// is the open ask for one; #41836 is a neighbouring HTTP-scoped request that
/// never mentions `_meta`.) So this returns `None` on every live call today. It
/// ships ahead of its sender because it is the only tier that can tell a Claude
/// subagent's call from its parent's: they share the session id, the process and
/// the connection, and differ only in what a client could choose to stamp here.
pub fn conversation_from_meta(
    meta: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Option<String> {
    let meta = meta?;
    CONVERSATION_META_KEYS.iter().find_map(|key| {
        let raw = meta.get(*key)?.as_str()?;
        let trimmed = raw.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

/// The `_meta` key Claude Code sends on every `tools/call` — see
/// `CONVERSATION_META_KEYS`'s doc and `no_sub_conversation_key_is_ever_probed`
/// for why this key must never be probed as a conversation identifier: it is
/// call-scoped, not conversation-scoped.
pub const TOOL_USE_ID_META_KEY: &str = "claudecode/toolUseId";

/// The tool-call id a client asserted on this request's `_meta`, if any.
///
/// Unlike [`conversation_from_meta`], this is deliberately CALL-scoped: it is
/// a fresh value on every `tools/call`, so it exists purely as a record-only
/// measurement join key and must never be folded into a conversation or
/// session key — that is exactly the mistake `MEASURED_TOO_FINE` denylists.
///
/// `None` covers every "the client said nothing" shape — absent `_meta`,
/// absent key, a non-string value, or whitespace — matching
/// [`conversation_from_meta`]'s silence rules exactly.
pub fn tool_use_id_from_meta(
    meta: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Option<String> {
    let meta = meta?;
    let raw = meta.get(TOOL_USE_ID_META_KEY)?.as_str()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The `_meta` key OpenCode sends the calling session's id in.
pub const OPENCODE_SESSION_META_KEY: &str = "ai.opencode/sessionID";

/// The OpenCode session id asserted on this request's `_meta`, if any, with
/// [`conversation_from_meta`]'s silence rules.
pub fn opencode_session_from_meta(
    meta: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Option<String> {
    let raw = meta?.get(OPENCODE_SESSION_META_KEY)?.as_str()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The argument key a companion hook stamps this call's principal into.
///
/// **Cross-repo twin:** `codescout-companion/hooks/principal-stamp.mjs` in the
/// claude-plugins repo writes this exact string (`const KEY`). Nothing builds the
/// two repos together, so a rename on either side must change both;
/// `the_principal_key_is_the_literal_the_companion_hook_stamps` pins this side.
///
/// **The vendor namespacing is structural, not decorative.** `.` and `/` cannot
/// occur in a Rust identifier, so this key can never collide with a real field
/// on any tool's input struct — which is the escape hatch
/// `cluster/addressing-without-an-escape-hatch` (IC-6) asks for, in place of a
/// claim that collision "cannot happen".
///
/// **What removing it does NOT buy, corrected 2026-09-14 by running it.** An
/// earlier draft of this comment said an injected key reaching a deserializer is
/// "refused, not ignored", citing 42 `deny_unknown_fields` sites. That was a
/// count of occurrences read as a count of tool-input gates, and it is wrong in
/// the widening direction. Measured: `doc(action="find", totallyUnknownField=…)`
/// returns normally, and so does `doc(action="event_create", …)` — it reaches the
/// database. The `doc` dispatcher **cannot** carry the derive (trying it broke
/// every `doc(update)` call — see `crate::tools::param_probe`'s module doc), and
/// `event_create::Args` gets a fresh map from `flatten_event_args` rather than
/// the top-level blob, so a stray top-level key never reaches the strict type.
///
/// So the removal is **hygiene and defence in depth**, not a live-outage guard:
/// an internal routing key has no business in a tool's input, and a tool that
/// tightens its schema later should not turn the companion into a breaking
/// change. Stated at its real strength, because the overstated version is what
/// made a cross-repo deploy-order hazard look larger than it is
/// (`knowledge-context-injection-session-log:F-4`, F-5).
pub const PRINCIPAL_ARG_KEY: &str = "dev.codescout.mcp/agentId";

/// Take the principal token a companion hook stamped onto this call's arguments,
/// **removing it** so no tool ever sees it.
///
/// The value is treated as opaque and conversation-scoped: the hook composes it
/// from the `session_id` and `agent_id` that its own `PreToolUse` payload
/// carries, because the two together are what identifies a principal and either
/// alone does not. `agent_id` alone conflates two sessions' parents — both
/// present as "no agent id" — measured at `knowledge-context-injection-session-log:W-2`.
/// The server does not re-derive the composition: its own ledger key comes from
/// a three-rank chain ([`resolve`]), not from one env var, so composing here
/// would risk a key that disagrees with the one the ledger was built with.
///
/// **Removal is unconditional once the key is present, and the return value is
/// not.** A non-string or whitespace value yields `None` — we do not know who is
/// calling — but it is stripped anyway. The reason is consistency rather than
/// rescue: a stamp we cannot read is still an internal routing key with no
/// business in a tool's input, and leaving only the MALFORMED ones behind would
/// make the strip's behaviour depend on the value's type, which nothing
/// downstream expects. (An earlier draft justified this by claiming an unread
/// stamp would be REFUSED by `deny_unknown_fields`; measured 2026-09-14, it is
/// silently ignored at the live tool surface — see [`PRINCIPAL_ARG_KEY`].)
///
/// Absent key ⇒ `None` and `input` untouched, which is every non-Claude client
/// and every session without the companion installed. That is the parent's case
/// too: a parent's `PreToolUse` payload carries no `agent_id` at all, so absence
/// means "this session's own parent" rather than "unknown".
pub fn principal_from_arguments(input: &mut serde_json::Value) -> Option<String> {
    let removed = input.as_object_mut()?.remove(PRINCIPAL_ARG_KEY)?;
    let trimmed = removed.as_str()?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

tokio::task_local! {
    /// Who is making the tool call currently in flight: the stamped principal
    /// (`<session_id>/<agent_id>`) of a subagent, else the session's own id. `None`
    /// when nothing identifies the caller at all (no companion, no harness id).
    ///
    /// Set once by `CodeScoutServer::call_tool_inner`, around the one future that
    /// reaches `Tool::call_content`, from the same value that picks the guide ledger
    /// to serve. A task-local rather than a `ToolContext` field because
    /// `ToolContext` is built with bare struct literals
    /// at ~250 sites, so a new required field ripples through files that have no
    /// business changing. No `tokio::spawn` sits between the scope and its readers.
    ///
    /// **This, not the process environment, is the caller's identity.** Reading
    /// `CLAUDE_CODE_SESSION_ID` per call yields one value for the whole process, so a
    /// parent and every subagent it spawns "are the same caller" under it — which is
    /// the false answer the activation guard gave until it was routed through here.
    static CALLER: Option<String>;
}

/// Run `future` with `caller` as [`current_caller`].
pub(crate) async fn scope_caller<F: std::future::Future>(
    caller: Option<String>,
    future: F,
) -> F::Output {
    CALLER.scope(caller, future).await
}

/// The caller of the tool call this task is serving; `None` outside a scope (tests
/// that call a tool directly) and when the caller is unidentified. Both mean the
/// same thing to a reader: do not assume this is anyone in particular.
pub(crate) fn current_caller() -> Option<String> {
    CALLER.try_with(|c| c.clone()).ok().flatten()
}

/// The agent behind a tool call, as far as the harness says who it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    /// The key this caller's project root is stored and looked up under: the
    /// stamped or recorded principal, else the OpenCode session id.
    pub key: String,
    /// Whether the caller is a subagent rather than a session's main agent.
    pub is_subagent: bool,
    /// The root this caller's unpinned calls resolve to, its own or an inherited one.
    pub root: Option<std::path::PathBuf>,
}

tokio::task_local! {
    /// Set by `CodeScoutServer::dispatch_tool_call` beside `CALLER`. Distinct from
    /// it: `CALLER` falls back to the session's own id, while this is `None`
    /// unless the call itself names its agent.
    static AGENT_CALLER: Option<Caller>;
}

/// Run `future` with `caller` as [`current_agent_caller`].
pub(crate) async fn scope_agent_caller<F: std::future::Future>(
    caller: Option<Caller>,
    future: F,
) -> F::Output {
    AGENT_CALLER.scope(caller, future).await
}

/// The [`Caller`] of the tool call this task is serving; `None` outside a call
/// and when the call names no agent.
pub fn current_agent_caller() -> Option<Caller> {
    AGENT_CALLER.try_with(|c| c.clone()).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    // agy leaves its shell the Claude id of the shell that started it, so that id must not name
    // the writer. The flag and the conversation read as `codescout box` reads them.
    // mutation: the agy variables are not probed; they are probed after the Claude id; an
    // unreadable root falls back to the Claude id; a conversation without the flag counts.
    #[test]
    fn an_agy_shell_outranks_the_claude_id_it_inherited() {
        let actor = |vars: &[(&str, &str)]| {
            let harness = harness_ids(|name| {
                vars.iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            });
            resolve(None, harness).id().map(str::to_string)
        };
        let claude = ("CLAUDE_CODE_SESSION_ID", "claude-1");
        let agent = ("ANTIGRAVITY_AGENT", "1");
        let conversation = ("ANTIGRAVITY_CONVERSATION_ID", "child-1");
        let metadata = |raw| ("ANTIGRAVITY_SOURCE_METADATA", raw);

        assert_eq!(
            actor(&[claude, agent, conversation]).as_deref(),
            Some("child-1")
        );
        assert_eq!(
            actor(&[
                claude,
                agent,
                conversation,
                metadata(r#"{"rootConversationId":"root-1"}"#)
            ])
            .as_deref(),
            Some("root-1")
        );
        assert_eq!(actor(&[claude, agent, conversation, metadata("{}")]), None);
        assert_eq!(actor(&[claude, conversation]).as_deref(), Some("claude-1"));
        assert_eq!(actor(&[claude]).as_deref(), Some("claude-1"));
    }

    #[test]
    fn an_explicit_id_wins_over_every_harness_var() {
        let key = resolve(
            Some("explicit-1".to_string()),
            [("CLAUDE_CODE_SESSION_ID", "harness-1".to_string())],
        );
        assert_eq!(
            key,
            SessionKey::Keyed {
                id: "explicit-1".to_string(),
                source: KeySource::Explicit
            }
        );
    }

    fn meta_map(pairs: &[(&str, serde_json::Value)]) -> serde_json::Map<String, serde_json::Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn a_conversation_id_is_read_from_the_namespaced_meta_key() {
        let m = meta_map(&[(CONVERSATION_META_KEYS[0], serde_json::json!("conv-7"))]);
        assert_eq!(conversation_from_meta(Some(&m)), Some("conv-7".to_string()));
    }

    #[test]
    fn a_conversation_id_is_trimmed_like_every_other_rank() {
        let m = meta_map(&[(CONVERSATION_META_KEYS[0], serde_json::json!("  conv-7\n"))]);
        assert_eq!(conversation_from_meta(Some(&m)), Some("conv-7".to_string()));
    }

    #[test]
    fn every_shape_of_client_silence_yields_no_conversation() {
        // Five DISTINCT ways a client can say nothing. Asserted per-shape rather
        // than as one aggregate: a mutation that revives exactly one of them
        // (say, accepting a non-string) must still red, and an aggregate
        // "returns None somewhere" would absorb it.
        assert_eq!(conversation_from_meta(None), None, "no _meta at all");
        assert_eq!(
            conversation_from_meta(Some(&meta_map(&[]))),
            None,
            "_meta present but empty"
        );
        assert_eq!(
            conversation_from_meta(Some(&meta_map(&[(
                "progressToken",
                serde_json::json!("p")
            )]))),
            None,
            "_meta carries someone else's key, not ours"
        );
        assert_eq!(
            conversation_from_meta(Some(&meta_map(&[(
                CONVERSATION_META_KEYS[0],
                serde_json::json!(42)
            )]))),
            None,
            "our key, non-string value"
        );
        assert_eq!(
            conversation_from_meta(Some(&meta_map(&[(
                CONVERSATION_META_KEYS[0],
                serde_json::json!("   ")
            )]))),
            None,
            "our key, whitespace-only"
        );
    }

    #[test]
    fn the_conversation_meta_key_stays_vendor_namespaced() {
        // `_meta` is a SHARED protocol slot: a bare key would collide with the
        // next vendor to want one. Shape, not spelling — `transports-wg#36` may
        // yet rename ours, and that rename must not red.
        assert!(
            !CONVERSATION_META_KEYS.is_empty(),
            "an empty probe list makes conversation_from_meta dead code while \
             every other test here still passes — assert the inputs exist first"
        );
        for key in CONVERSATION_META_KEYS {
            assert!(
                key.contains('/') || key.contains('.') || key.contains('-'),
                "probe key must be vendor-namespaced, not bare: {key}"
            );
        }
    }

    #[test]
    fn an_opencode_session_is_read_from_its_meta_key() {
        // Literal wire key, for the reason `a_tool_use_id_is_read_from_its_meta_key` gives.
        let m = meta_map(&[("ai.opencode/sessionID", serde_json::json!(" ses_1 "))]);
        assert_eq!(
            opencode_session_from_meta(Some(&m)),
            Some("ses_1".to_string())
        );
        assert_eq!(opencode_session_from_meta(None), None);
        assert_eq!(opencode_session_from_meta(Some(&meta_map(&[]))), None);
        for silent in [serde_json::json!(42), serde_json::json!("  ")] {
            let m = meta_map(&[("ai.opencode/sessionID", silent)]);
            assert_eq!(opencode_session_from_meta(Some(&m)), None);
        }
    }

    #[test]
    fn a_tool_use_id_is_read_from_its_meta_key() {
        // Literal wire key, not `TOOL_USE_ID_META_KEY` — this pins the const's
        // VALUE. Building `_meta` from the const itself would leave this test
        // green even if the const drifted from what Claude Code actually
        // sends (e.g. to "claudecode/tool_use_id"): production and fixture
        // would drift together and every row would silently record NULL.
        let m = meta_map(&[("claudecode/toolUseId", serde_json::json!(" toolu_01ABC "))]);
        assert_eq!(
            tool_use_id_from_meta(Some(&m)),
            Some("toolu_01ABC".to_string())
        );
    }

    #[test]
    fn every_shape_of_client_silence_yields_no_tool_use_id() {
        assert_eq!(tool_use_id_from_meta(None), None);
        assert_eq!(tool_use_id_from_meta(Some(&meta_map(&[]))), None);
        assert_eq!(
            tool_use_id_from_meta(Some(&meta_map(&[(
                TOOL_USE_ID_META_KEY,
                serde_json::json!(7)
            )]))),
            None
        );
        assert_eq!(
            tool_use_id_from_meta(Some(&meta_map(&[(
                TOOL_USE_ID_META_KEY,
                serde_json::json!("  ")
            )]))),
            None
        );
    }

    #[test]
    fn a_tool_use_id_never_becomes_a_conversation_key() {
        // This pins the `MEASURED_TOO_FINE` intent against the new reader: a
        // map holding ONLY the call-scoped tool-use-id key must never resolve
        // as a conversation, however plausible a probe might look.
        let m = meta_map(&[(TOOL_USE_ID_META_KEY, serde_json::json!("toolu_01ABC"))]);
        assert_eq!(conversation_from_meta(Some(&m)), None);
    }

    #[test]
    fn no_sub_conversation_key_is_ever_probed() {
        // Keys OBSERVED on the wire (2026-09-13) that are finer than a
        // conversation. Probing any would re-arm every topic on every call or
        // turn — the over-delivery this ledger exists to prevent, and strictly
        // worse than probing nothing.
        //
        // A denylist rather than a substring heuristic, because
        // `claudecode/toolUseId` advertises nothing about its granularity in its
        // name — and it is the one someone would reach for, having looked at a
        // real `_meta` and correctly noticed it is populated on every call.
        const MEASURED_TOO_FINE: &[&str] = &[
            "claudecode/toolUseId",  // Claude Code 2.1.270 — per tool call
            "progressToken",         // per request
            "x-codex-turn-metadata", // Codex CLI — per turn
        ];
        for key in CONVERSATION_META_KEYS {
            assert!(
                !MEASURED_TOO_FINE.contains(key),
                "key is finer than a conversation and must not be probed: {key}"
            );
            assert!(
                !key.to_ascii_lowercase().contains("turn"),
                "a turn-granularity key must never be probed: {key}"
            );
        }
    }

    /// The happy path, and the half that `deny_unknown_fields` depends on:
    /// the key must be GONE from `input` afterwards, not merely read.
    #[test]
    fn a_principal_token_is_taken_and_removed_from_the_arguments() {
        let mut input = serde_json::json!({
            "pattern": "foo",
            "dev.codescout.mcp/agentId": "sess-1/agent-a",
        });
        assert_eq!(
            principal_from_arguments(&mut input),
            Some("sess-1/agent-a".to_string())
        );
        assert!(
            input.get(PRINCIPAL_ARG_KEY).is_none(),
            "the stamp must not survive into the tool's input"
        );
        assert_eq!(
            input,
            serde_json::json!({"pattern": "foo"}),
            "nothing but the stamp may be disturbed"
        );
    }

    /// The case the early-return version gets wrong. A malformed stamp must not
    /// become a REFUSED tool call: to `deny_unknown_fields` an unknown key of the
    /// wrong type is exactly as fatal as one of the right type, so removal has to
    /// happen before the string check, not after it.
    ///
    /// Mutating `principal_from_arguments` to `removed.as_str()?` *before* the
    /// `remove` — i.e. reading without taking — kills this and leaves the happy-path
    /// test above green.
    #[test]
    fn a_malformed_principal_is_stripped_rather_than_left_in_the_arguments() {
        for bad in [
            serde_json::json!(42),
            serde_json::json!(null),
            serde_json::json!({"nested": true}),
            serde_json::json!(["a"]),
        ] {
            let mut input = serde_json::json!({"pattern": "foo"});
            input[PRINCIPAL_ARG_KEY] = bad.clone();
            assert_eq!(
                principal_from_arguments(&mut input),
                None,
                "a {bad} stamp names no principal"
            );
            assert!(
                input.get(PRINCIPAL_ARG_KEY).is_none(),
                "a {bad} stamp must still be stripped"
            );
        }
    }

    /// Whitespace is "the hook said nothing", matching every other rank in this
    /// module — and it is stripped all the same, for the reason above.
    #[test]
    fn a_blank_principal_names_nobody_and_is_still_stripped() {
        for blank in ["", "   ", "\t\n"] {
            let mut input = serde_json::json!({"dev.codescout.mcp/agentId": blank});
            assert_eq!(principal_from_arguments(&mut input), None);
            assert!(input.get(PRINCIPAL_ARG_KEY).is_none());
        }
    }

    /// Every session without the companion, and every non-Claude client. The
    /// arguments must come out byte-identical, because this is the overwhelmingly
    /// common path and it must cost nothing and change nothing.
    #[test]
    fn no_stamp_leaves_the_arguments_untouched() {
        let original = serde_json::json!({"pattern": "foo", "glob": "*.rs"});
        let mut input = original.clone();
        assert_eq!(principal_from_arguments(&mut input), None);
        assert_eq!(input, original);

        // A non-object body is the other silence shape, and must not panic.
        let mut scalar = serde_json::json!("not an object");
        assert_eq!(principal_from_arguments(&mut scalar), None);
    }

    /// Pins the collision argument the const's doc comment makes, so that a later
    /// "tidy" rename to a plain identifier (`agentId`, `_principal`) reds here
    /// rather than silently re-opening the IC-6 hazard. A key that CAN be spelled
    /// as a Rust field name can collide with one.
    #[test]
    fn the_principal_key_cannot_be_spelled_as_a_rust_field_name() {
        assert!(
            PRINCIPAL_ARG_KEY.contains('.') && PRINCIPAL_ARG_KEY.contains('/'),
            "{PRINCIPAL_ARG_KEY} must keep a character no Rust identifier may contain"
        );
        assert!(
            !PRINCIPAL_ARG_KEY
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_'),
            "{PRINCIPAL_ARG_KEY} is spellable as an identifier and could collide with a real field"
        );
        assert!(
            PRINCIPAL_ARG_KEY.starts_with("dev.codescout.mcp/"),
            "vendor prefix is what keeps this disjoint from another sender's key"
        );
    }
    /// The full wire literal, not only its prefix. The companion's
    /// `codescout-companion/hooks/principal-stamp.mjs` (claude-plugins repo,
    /// `const KEY = 'dev.codescout.mcp/agentId'`) stamps this
    /// key onto every call's arguments, and [`PRINCIPAL_ARG_KEY`] is the read side of
    /// that one key. No build checks the two repos against each other, so a rename on
    /// EITHER side must change both; this test is what reds when only this side moves
    /// (the prefix check above stays green under `…/agentID` or `…/principal`).
    #[test]
    fn the_principal_key_is_the_literal_the_companion_hook_stamps() {
        assert_eq!(
            PRINCIPAL_ARG_KEY, "dev.codescout.mcp/agentId",
            "changing this key changes the wire contract with principal-stamp.mjs; \
         change the hook in the same release or every subagent call loses its principal"
        );
    }

    #[test]
    fn a_harness_var_is_used_when_no_explicit_id_is_set() {
        let key = resolve(None, [("CLAUDE_CODE_SESSION_ID", "harness-1".to_string())]);
        assert_eq!(
            key,
            SessionKey::Keyed {
                id: "harness-1".to_string(),
                source: KeySource::Harness
            }
        );
    }

    #[test]
    fn harness_vars_are_probed_in_order_and_the_first_non_empty_wins() {
        // Kills a mutation that collects into a set, or takes the LAST match.
        let key = resolve(
            None,
            [("FIRST", "a".to_string()), ("SECOND", "b".to_string())],
        );
        assert_eq!(key.id(), Some("a"));
    }

    #[test]
    fn a_blank_or_whitespace_value_counts_as_absent_at_every_rank() {
        // Kills a mutation checking `is_some()` rather than non-empty-after-trim.
        let key = resolve(
            Some("   ".to_string()),
            [
                ("A", String::new()),
                ("B", "\t\n".to_string()),
                ("C", "real".to_string()),
            ],
        );
        assert_eq!(key.id(), Some("real"));
    }

    #[test]
    fn an_id_is_trimmed_before_use() {
        // A trailing newline is what a file-written id looks like; keying on the
        // untrimmed form silently splits one conversation across two ledgers.
        let key = resolve(Some("  abc-123\n".to_string()), []);
        assert_eq!(key.id(), Some("abc-123"));
    }

    #[test]
    fn no_source_at_all_is_anonymous_not_a_generated_id() {
        // Kills the old `unwrap_or_else(|| Uuid::new_v4())` tail, which persisted
        // a ledger under a key nothing could ever match again.
        assert_eq!(resolve(None, []), SessionKey::Anonymous);
    }
}
