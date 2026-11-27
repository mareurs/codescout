//! `get_guide(topic)` tool — returns deep guidance text as the tool result.
//!
//! Topics are content files embedded at build time. See
//! `docs/superpowers/specs/2026-05-19-mcp-prompt-channel-redesign-design.md`
//! for the design.

use anyhow::Result;
use serde_json::{json, Value};
use std::collections::BTreeMap;

use crate::tools::core::{RecoverableError, Tool, ToolContext};

pub struct GetGuide {
    topics: BTreeMap<&'static str, &'static str>,
}

impl GetGuide {
    pub fn new() -> Self {
        let mut topics: BTreeMap<&'static str, &'static str> = BTreeMap::new();
        for &topic in crate::prompts::GUIDE_TOPICS {
            if let Some(body) = crate::prompts::topic_body(topic) {
                topics.insert(topic, body);
            }
        }
        Self { topics }
    }

    /// The text of `topic`: a registered body, or, for `box`, the card and the citation grammar
    /// built from the running binary. `None` for a name no guide has.
    fn topic_text(&self, topic: &str) -> Option<String> {
        if topic == "box" {
            return Some(box_topic_body());
        }
        self.topics.get(topic).map(|body| (*body).to_string())
    }

    /// [`Tool::call`] with the directory of the box ledgers given, so a test records the box card
    /// in a temporary directory and not in the per-user state folder.
    async fn call_in(
        &self,
        input: Value,
        ctx: &ToolContext,
        hints_dir: Option<std::path::PathBuf>,
    ) -> Result<Value> {
        let topic = input.get("topic").and_then(|v| v.as_str());
        match topic {
            None => Ok(json!({
                "topics": crate::prompts::PUBLIC_GUIDE_TOPICS,
                "summaries": {
                    "box": "the box CLI card (codescout box help, live) and the citation grammar",
                    "scribe": "hand a tracker edit to a background fork and keep working: launch recipe, scribe contract, reply shape"
                }
            })),
            Some(t) => match self.topic_text(t) {
                Some(body) => {
                    // Participate in the per-session `guide_hints_emitted` ledger so
                    // explicit fetches and auto-injected hints share one keyspace:
                    //  - first fetch of `t` marks it emitted, so a later auto-inject of
                    //    the same topic is suppressed (and an auto-inject suppresses a
                    //    later explicit fetch's "first" status);
                    //  - a repeat fetch is flagged so a caller still holding the guide can
                    //    skip re-reading it. The flag must NOT assert that the CALLER
                    //    fetched it: without the companion's per-subagent principal stamp
                    //    the ledger is shared parent<->subagent, so a SUBAGENT's very first
                    //    fetch takes this branch, with an empty context. (With the stamp,
                    //    each subagent has its own ledger — docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md
                    //    — but the note cannot tell which case it is in.)
                    //    Wording like "you already fetched this" is false for
                    //    it and invites it to discard the body it just received.
                    //    docs/issues/2026-09-01-subagent-told-to-skip-guides-it-never-received.md
                    // The body is NEVER withheld: the ledger is not cleared on `/compact`,
                    // so a legitimate post-compaction re-fetch must still return the guide.
                    // `insert` returns false when the topic was already present.
                    let first_fetch = ctx.guide_hints_emitted.lock().insert(t.to_string());
                    let note = if first_fetch {
                        format!(
                            "This guide is static and now in your context. Don't re-call \
                             get_guide(\"{t}\") this session unless your context was compacted."
                        )
                    } else {
                        format!(
                            "get_guide(\"{t}\") was already delivered once to this ledger — \
                             to you, or, where subagents share their parent's ledger (no \
                             per-subagent stamp from the companion hook), possibly to a \
                             DIFFERENT agent. \
                             The full body above is authoritative: if it is not already in \
                             your context, read it. (A caller that still holds its earlier \
                             copy can skip re-reading; re-fetch after compaction is normal.)"
                        )
                    };
                    if t == "box" {
                        let ledger = ctx.guide_hints_emitted.lock();
                        stamp_box_card(&ledger, hints_dir);
                    }
                    Ok(json!({ "topic": t, "body": body, "note": note }))
                }
                None => {
                    let available = crate::prompts::PUBLIC_GUIDE_TOPICS.join(", ");
                    Err(RecoverableError::with_hint(
                        format!("unknown topic '{t}'"),
                        format!("available topics: {available}"),
                    )
                    .into())
                }
            },
        }
    }
}

impl Default for GetGuide {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Tool for GetGuide {
    fn name(&self) -> &str {
        "get_guide"
    }

    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::read_only_closed()
    }

    fn description(&self) -> &str {
        "Box workflows and conventions. Omit topic to list the guides: box (the box CLI card and the citation grammar), scribe (hand tracker edits to a background fork)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "topic": {
                    "type": "string",
                    "description": "Topic to fetch. Omit to list available topics.",
                    "enum": crate::prompts::PUBLIC_GUIDE_TOPICS
                }
            },
            "additionalProperties": false
        })
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> Result<Value> {
        self.call_in(input, ctx, crate::cli::call::guide_hints_dir())
            .await
    }

    fn force_inline(&self) -> bool {
        // A guide is documentation the agent explicitly asked to READ; handing
        // back a `@tool_*` buffer reference defeats that. Always return the full
        // body inline, regardless of size.
        true
    }
}

/// The body of `get_guide("box")`: the box CLI card as the running binary prints it, shown with
/// the call that prints it, then the citation grammar every box shares.
///
/// The card comes from [`crate::cli::boxes::core::help_text`] in this process, so the guide
/// cannot drift from the binary and no second `codescout` on `PATH` can answer instead. The
/// grammar is the `## Citing` part of `tracker-conventions`, which stays its one home.
fn box_topic_body() -> String {
    let card = crate::cli::boxes::core::help_text(std::path::Path::new("."), None, None)
        .unwrap_or_else(|e| e.to_string());
    let grammar = crate::prompts::topic_body("tracker-conventions")
        .and_then(|body| body.find("\n## Citing").map(|i| &body[i + 1..]))
        .unwrap_or_default();
    format!(
        "# Boxes\n\n\
         `codescout box` lists the boxes of this project; `codescout box <key>` opens one.\n\n\
         `codescout box help` prints:\n\n\
         ```text\n{card}\n```\n\n{grammar}"
    )
}

/// Record that the box card reached the agent, so its next `codescout box <key>` prints the one
/// core line and not the card again. `true` when this call recorded it.
///
/// Only the parent principal stamps: a subagent shares the parent's box ledger, and the parent
/// may not have seen the card. The id is the ledger's current key, never the process
/// environment: after `/clear` the server keeps the old `CLAUDE_CODE_SESSION_ID` while the
/// ledger is rekeyed to the new conversation. An unkeyed ledger (Codex, a script) stamps nothing.
fn stamp_box_card(
    ledger: &crate::tools::guide_ledger::GuideLedger,
    hints_dir: Option<std::path::PathBuf>,
) -> bool {
    if ledger.caller_is_subagent() {
        return false;
    }
    let session = crate::cli::boxes::core::Session::new(ledger.key().map(String::from), hints_dir);
    crate::cli::boxes::core::first_box_call(&session)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn ctx() -> ToolContext {
        ToolContext {
            agent: crate::agent::Agent::new(None).await.unwrap(),
            lsp: crate::lsp::LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            // Mid-session, not a bare default: the session opener fires on the
            // first guide-eligible call of a truly empty ledger and appends a
            // second content block to `call_content`'s response. Only
            // `get_guide_large_topic_returns_full_body_inline_not_buffered` goes
            // through `call_content`, and that is the test this seeding exists
            // for — see its doc comment.
            //
            // Note for whoever extends this module: the seeded topic IS
            // `SESSION_OPENING_GUIDE` ("project-activation-bootstrap"), so for
            // `get_guide_returns_project_activation_bootstrap_body` the seed
            // makes `first_fetch` false and `GetGuide::call` returns the
            // prior-delivery note rather than the "Don't re-call" one. The
            // BODY is byte-identical across both branches, which is all that
            // test asserts on — but a note assertion added here would be
            // reading the seeded branch, not the fresh one. Both note branches
            // are covered explicitly by `repeat_fetch_keeps_body_and_flags_static`
            // on an unaffected topic. Opener delivery itself is covered by
            // `server::guide_hint_tests`, per `GuideLedger::mid_session`'s own
            // doc comment.
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
                crate::tools::guide_ledger::GuideLedger::mid_session(),
            )),
            workspace_override: None,
        }
    }

    #[tokio::test]
    async fn get_guide_lists_topics_with_no_arg() {
        let g = GetGuide::new();
        let result = g.call(json!({}), &ctx().await).await.unwrap();
        let names: Vec<&str> = result["topics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(names, crate::prompts::PUBLIC_GUIDE_TOPICS);
        assert_eq!(names, ["box", "scribe"]);
    }

    /// Decision B of the design: step 1 lists two topics, and the rest stay reachable by exact
    /// name until step 2 retires automatic delivery.
    #[tokio::test]
    async fn an_internal_topic_named_exactly_still_returns_its_body() {
        let g = GetGuide::new();
        for topic in ["librarian", "tracker-conventions"] {
            let result = g
                .call(json!({ "topic": topic }), &ctx().await)
                .await
                .unwrap();
            assert_eq!(
                result["body"].as_str(),
                crate::prompts::topic_body(topic),
                "{topic}"
            );
        }
    }

    #[tokio::test]
    async fn untrusted_content_is_gone() {
        assert!(crate::prompts::topic_body("untrusted-content").is_none());
        let err = GetGuide::new()
            .call(json!({ "topic": "untrusted-content" }), &ctx().await)
            .await
            .unwrap_err();
        let rec = err
            .downcast_ref::<RecoverableError>()
            .expect("should be RecoverableError");
        assert!(rec.message.contains("unknown topic"));
    }

    fn session_in(dir: &tempfile::TempDir, id: &str) -> crate::cli::boxes::core::Session {
        crate::cli::boxes::core::Session::new(Some(id.into()), Some(dir.path().to_path_buf()))
    }

    #[tokio::test]
    async fn box_body_is_the_live_help_then_the_citation_grammar() {
        let body = box_topic_body();
        let card =
            crate::cli::boxes::core::help_text(std::path::Path::new("."), None, None).unwrap();
        assert!(body.contains("`codescout box help` prints:"));
        assert!(
            body.contains(&format!("```text\n{card}\n```")),
            "the card must appear verbatim in a text fence"
        );
        assert!(body.contains(
            "`codescout box` lists the boxes of this project; `codescout box <key>` opens one."
        ));
        assert!(body.contains("## Citing"));
        assert!(body.contains("**Rests on:**"));
        assert!(
            !body.contains("A file outside"),
            "the layout paragraph of tracker-conventions is not copied"
        );
    }

    #[tokio::test]
    async fn get_guide_box_returns_the_composed_body() {
        let result = GetGuide::new()
            .call(json!({ "topic": "box" }), &ctx().await)
            .await
            .unwrap();
        assert_eq!(result["topic"].as_str(), Some("box"));
        assert_eq!(result["body"].as_str(), Some(box_topic_body().as_str()));
    }

    #[tokio::test]
    async fn a_parent_fetch_stamps_the_card_and_a_subagent_or_anonymous_one_does_not() {
        use crate::cli::boxes::core::first_box_call;
        let dir = tempfile::TempDir::new().unwrap();
        let hints = Some(dir.path().to_path_buf());

        let mut parent = crate::tools::guide_ledger::GuideLedger::anonymous(None);
        parent.rekey("s1");
        assert!(stamp_box_card(&parent, hints.clone()));
        assert!(!first_box_call(&session_in(&dir, "s1")));

        let mut sub = crate::tools::guide_ledger::GuideLedger::anonymous(None);
        sub.rekey("s2");
        sub.set_caller_is_subagent(true);
        assert!(!stamp_box_card(&sub, hints.clone()));
        assert!(first_box_call(&session_in(&dir, "s2")));

        let anonymous = crate::tools::guide_ledger::GuideLedger::anonymous(None);
        assert!(!stamp_box_card(&anonymous, hints));
    }

    #[tokio::test]
    async fn a_second_box_fetch_keeps_the_body_and_flags_the_repeat() {
        let g = GetGuide::new();
        let tc = ctx().await;
        let first = g.call(json!({ "topic": "box" }), &tc).await.unwrap();
        let second = g.call(json!({ "topic": "box" }), &tc).await.unwrap();
        assert_eq!(first["body"], second["body"]);
        assert!(first["note"].as_str().unwrap().contains("Don't re-call"));
        assert!(second["note"]
            .as_str()
            .unwrap()
            .contains("already delivered"));
    }

    /// After `/clear` the server keeps the old `CLAUDE_CODE_SESSION_ID` while the ledger is
    /// rekeyed to the new conversation, so the stamp follows the ledger's key. No environment
    /// variable is set here.
    #[tokio::test]
    async fn a_rekeyed_ledger_stamps_the_new_conversation() {
        use crate::cli::boxes::core::first_box_call;
        let dir = tempfile::TempDir::new().unwrap();
        let mut ledger = crate::tools::guide_ledger::GuideLedger::anonymous(None);
        ledger.rekey("old");
        ledger.rekey("new");
        assert!(stamp_box_card(&ledger, Some(dir.path().to_path_buf())));
        assert!(!first_box_call(&session_in(&dir, "new")));
        assert!(first_box_call(&session_in(&dir, "old")));
    }

    /// The fetch of a box card goes through `call_in`, so the stamp is the one the real call
    /// makes. Only `box` records the card, and only under a keyed ledger.
    #[tokio::test]
    async fn a_box_fetch_through_call_stamps_the_card_of_a_keyed_ledger() {
        use crate::cli::boxes::core::first_box_call;
        let dir = tempfile::TempDir::new().unwrap();
        let hints = Some(dir.path().to_path_buf());
        let g = GetGuide::new();

        let tc = ctx().await;
        tc.guide_hints_emitted.lock().rekey("s1");
        g.call_in(json!({ "topic": "scribe" }), &tc, hints.clone())
            .await
            .unwrap();
        assert!(
            first_box_call(&session_in(&dir, "s1")),
            "scribe must not record the box card"
        );

        let tc = ctx().await;
        tc.guide_hints_emitted.lock().rekey("s2");
        g.call_in(json!({ "topic": "box" }), &tc, hints)
            .await
            .unwrap();
        assert!(
            !first_box_call(&session_in(&dir, "s2")),
            "the fetch of box must record the card under the ledger key"
        );
    }

    #[tokio::test]
    async fn no_arg_summaries_cover_every_topic() {
        // The summaries map in `call` is hand-maintained in parallel with the public list; this
        // pins the two together so a public topic cannot ship without a listing summary.
        let g = GetGuide::new();
        let result = g.call(json!({}), &ctx().await).await.unwrap();
        let summaries = result["summaries"].as_object().unwrap();
        for &topic in crate::prompts::PUBLIC_GUIDE_TOPICS {
            assert!(
                summaries
                    .get(topic)
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.is_empty()),
                "public topic '{topic}' has no summary in the no-arg listing"
            );
        }
        assert_eq!(summaries.len(), crate::prompts::PUBLIC_GUIDE_TOPICS.len());
    }

    #[tokio::test]
    async fn get_guide_returns_librarian_body() {
        let g = GetGuide::new();
        let result = g
            .call(json!({"topic": "librarian"}), &ctx().await)
            .await
            .unwrap();
        assert_eq!(result["topic"].as_str(), Some("librarian"));
        let body = result["body"].as_str().unwrap();
        assert!(!body.is_empty());
        assert!(
            body.contains("artifact"),
            "should mention artifact in librarian guide"
        );
    }

    #[tokio::test]
    async fn get_guide_large_topic_returns_full_body_inline_not_buffered() {
        // Regression: get_guide must return the ENTIRE guide inline regardless of
        // size — never a `@tool_*` buffer handle. The `librarian` topic is ~14 KB,
        // well above the ~10 KB (MAX_INLINE_TOKENS * 4) inline-buffer threshold, so
        // without GetGuide's `force_inline()` override, call_content's overflow
        // branch would divert it to the output buffer and return only a ref handle.
        //
        // Uses the shared `ctx()`, which starts mid-session, so the session
        // opener does not append its extra content block here. That seeding is
        // belt-and-braces rather than load-bearing: `call_content` builds
        // `blocks = vec![primary]` and only then pushes any guide block, so
        // `content.first()` is this tool's own output whatever the ledger
        // holds. The shape assertions below are what actually carry the guard —
        // an empty ledger would leave them green.
        let g = GetGuide::new();
        let ctx = ctx().await;

        // Sanity: the body must actually exceed the inline threshold, otherwise
        // this test would still pass even if `force_inline()` were removed.
        let val = g.call(json!({"topic": "librarian"}), &ctx).await.unwrap();
        let json_len = serde_json::to_string(&val).unwrap().len();
        assert!(
            json_len > 10_000,
            "librarian guide must exceed the ~10 KB inline threshold for this \
             test to be meaningful, got {json_len} bytes"
        );

        let content = g
            .call_content(json!({"topic": "librarian"}), &ctx)
            .await
            .unwrap();

        // Assert on the primary block's actual shape rather than the block
        // count. A count is a proxy for "inline, not buffered" — and the proxy
        // is what broke here: Phase C made `content.len() == 2` a legitimate,
        // unrelated outcome (session opener + guide body) for a ledger that
        // starts empty, without the guide itself ever being buffered. The
        // property this test is named for is about the PRIMARY block's shape,
        // so check that directly.
        let primary = content
            .first()
            .expect("call_content must return at least one block");
        let text = primary.as_text().map(|t| t.text.as_str()).unwrap_or("");
        assert!(
            !text.contains("@tool_"),
            "guide must NOT be diverted to a @tool_ buffer handle, got: {}",
            &text[..text.len().min(200)]
        );
        assert!(
            text.contains("artifact"),
            "the full librarian guide body must be present inline in the primary block"
        );
        assert!(
            text.len() > 10_000,
            "primary block must carry the full ~14 KB guide body inline, not a short \
             buffer-ref envelope — got {} bytes",
            text.len()
        );
    }

    #[tokio::test]
    async fn get_guide_unknown_topic_is_recoverable() {
        let g = GetGuide::new();
        let err = g
            .call(json!({"topic": "nonexistent"}), &ctx().await)
            .await
            .unwrap_err();
        let rec = err
            .downcast_ref::<RecoverableError>()
            .expect("should be RecoverableError");
        assert!(rec.message.contains("unknown topic"));
        assert_eq!(rec.hint().unwrap(), "available topics: box, scribe");
    }

    #[tokio::test]
    async fn get_guide_refuses_the_retired_error_handling_topic() {
        let guide = GetGuide::new();
        let error = guide
            .call(json!({"topic": "error-handling"}), &ctx().await)
            .await
            .unwrap_err();
        let refusal = error.downcast_ref::<RecoverableError>().unwrap();
        assert!(refusal.message.contains("error-handling"));
        assert_eq!(refusal.hint(), Some("available topics: box, scribe"));
    }

    #[tokio::test]
    async fn every_topic_has_non_empty_body() {
        // Drift guard: every topic registered in GetGuide::new() must point at
        // an include_str! that yields a non-empty (substantive) body. Catches
        // the "add a topic, point it at the wrong/empty file" mistake at test
        // time rather than at session time when an LLM gets back "".
        let g = GetGuide::new();
        let topics: Vec<&str> = g.topics.keys().copied().collect();
        assert!(
            !topics.is_empty(),
            "GetGuide must register at least one topic"
        );

        for name in topics {
            let result = g
                .call(json!({"topic": name}), &ctx().await)
                .await
                .unwrap_or_else(|e| panic!("topic '{name}' failed: {e}"));
            let body = result["body"]
                .as_str()
                .unwrap_or_else(|| panic!("topic '{name}' returned no body field"));
            assert!(
                body.len() > 100,
                "topic '{name}' body suspiciously short ({} bytes) — likely empty or wrong include_str! target",
                body.len()
            );
        }
    }

    #[tokio::test]
    async fn schema_enum_matches_registered_topics() {
        // Drift guard: the input_schema's `topic` enum must list exactly the topics the
        // no-argument listing shows: the public set. Otherwise a public topic works at runtime
        // but is not advertised to clients that validate against the schema, or vice versa.
        let g = GetGuide::new();
        let schema = g.input_schema();
        assert_eq!(
            schema["properties"]["topic"]["enum"],
            json!(["box", "scribe"])
        );
        let list = g.call(json!({}), &ctx().await).await.unwrap();
        assert_eq!(list["topics"], schema["properties"]["topic"]["enum"]);
    }

    #[tokio::test]
    async fn repeat_fetch_keeps_body_and_flags_static() {
        // Regression (docs/issues/2026-06-11-get-guide-no-session-dedup): get_guide
        // must participate in the guide_hints_emitted ledger. Two fetches of the same
        // topic in one session (SHARED ctx) must (1) both return the full body — never
        // withhold, so post-/compact recovery still works — and (2) carry a note that
        // flips from "don't re-call" on the first fetch to a prior-delivery notice on
        // the repeat.
        //
        // The repeat branch is ALSO where a SUBAGENT's very first fetch lands whenever
        // it shares its parent's ledger (no per-subagent principal stamp). So the repeat note
        // is asserted here to stay context-neutral: it may not claim this caller
        // already fetched the guide, and may not tell it to skip the body outright.
        // docs/issues/2026-09-01-subagent-told-to-skip-guides-it-never-received.md
        let g = GetGuide::new();
        let tc = ctx().await;

        let first = g
            .call(json!({"topic": "tracker-conventions"}), &tc)
            .await
            .unwrap();
        assert!(!first["body"].as_str().unwrap().is_empty());
        let first_note = first["note"].as_str().expect("first fetch has a note");
        assert!(
            first_note.contains("Don't re-call"),
            "first fetch should discourage re-calling, got: {first_note}"
        );

        // The fetch registered the topic in the shared ledger.
        assert!(tc
            .guide_hints_emitted
            .lock()
            .contains("tracker-conventions"));

        let second = g
            .call(json!({"topic": "tracker-conventions"}), &tc)
            .await
            .unwrap();
        // Body is still returned in full on the repeat — never a stub.
        assert_eq!(
            second["body"].as_str(),
            first["body"].as_str(),
            "repeat fetch must return the identical full body, not a stub"
        );
        let second_note = second["note"].as_str().expect("repeat fetch has a note");
        assert!(
            second_note.contains("already delivered"),
            "repeat fetch note should flag the prior delivery, got: {second_note}"
        );
        assert_ne!(
            first_note, second_note,
            "the note must distinguish a first fetch from a repeat"
        );
        assert!(
            !second_note.contains("You already fetched"),
            "the note must not assert THIS caller fetched it — a subagent's first fetch \
             lands on this branch with an empty context; got: {second_note}"
        );
        assert!(
            second_note.contains("if it is not already in your context, read it"),
            "the note must tell a caller lacking the guide to read the body it just \
             received, not to skip it; got: {second_note}"
        );
    }

    #[tokio::test]
    async fn get_guide_returns_project_activation_bootstrap_body() {
        let g = GetGuide::new();
        let result = g
            .call(
                json!({ "topic": "project-activation-bootstrap" }),
                &ctx().await,
            )
            .await
            .unwrap();
        let body = result["body"].as_str().expect("body must be a string");
        assert!(body.contains("Phase 0"), "guide must include Phase 0");
        assert!(
            body.contains("reconnaissance"),
            "guide must include the reconnaissance trigger"
        );
    }
    /// `progressive-disclosure` declares sections, so an overflow ships only some of them. An
    /// explicit fetch still returns the whole topic, the pull-only parts included.
    #[tokio::test]
    async fn get_guide_returns_every_section_of_progressive_disclosure() {
        let g = GetGuide::new();
        let result = g
            .call(json!({ "topic": "progressive-disclosure" }), &ctx().await)
            .await
            .unwrap();
        let body = result["body"].as_str().expect("body must be a string");
        for heading in [
            "## Output budgets",
            "## Reading a buffer",
            "## Buffer internals",
            "the `.err` suffix",
            "## Background jobs: start, end the turn, read after the wake",
            "## Background jobs: when no wake arrives, and waiting on another process",
            "## Path-relative annotation",
            "## Anti-patterns",
        ] {
            assert!(
                body.contains(heading),
                "an explicit fetch must return every section; missing {heading:?}"
            );
        }
    }
}
