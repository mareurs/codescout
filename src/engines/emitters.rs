//! The post-phase body of each registered engine, and **the production path**
//! as of Plan 3: `Tool::call_content` (`src/tools/core/types.rs`) calls
//! [`super::coordinator::run_post`], which dispatches here through `ENGINES`'
//! `emit_post` pointers.
//!
//! These functions were moved verbatim out of `call_content`'s inlined
//! fan-out. For 35 commits the two copies coexisted under a standing
//! requirement to stay byte-identical — only ever *one* of them running,
//! this one being unreachable — and that requirement is now **discharged**:
//! the inlined branch is deleted and this is the only copy.
//!
//! **What established the move was faithful, and what did not.** A reviewer
//! compared the deleted block against these functions clause by clause and
//! `diff`'d the rule wrapper literal; separately, the bodies below are
//! unchanged since Plan 2 committed them (`cb6aed69`, patch-id
//! `7b18f0c4494b0104cba822b8e335dae351ef5896` — cited as a patch-id because
//! `experiments` is rebased after every ship, and a `HEAD`-relative claim is
//! the most volatile form there is), so the two copies never diverged in the
//! first place. The p50 guide total was *unchanged* across the cut at 11,872
//! bytes, which is consistent with faithfulness and is **not** a proof of it.
//! `a_p50_session_stays_under_the_committed_emission_byte_ceiling` (renamed
//! from `..._guide_byte_ceiling`, Plan 3 Task 2) runs every call through
//! `call_tool_checked`, which stamps the opener's ledger key first — so
//! `emit_session_opener` declines on all six shapes and the total still never
//! sees engine 7's bytes. Its `shape_total` used to sum only blocks
//! containing `<!-- auto-injected get_guide(`, so operator-rule bytes counted
//! zero; that filter is gone, and the widened total (12,116 B against a
//! `CEILING` of 12,244 — corrected 2026-09-02, fix round 1, from an initial
//! 13,300 that was never derived) is now capable of seeing operator-rule
//! bytes, though this fixture's shapes trigger none. The blindness the filter
//! left, and the fix, are both filed and *measured*, not merely suspected:
//! `docs/issues/archive/2026-09-02-a-byte-ceiling-test-cannot-see-a-member-stop-delivering.md`
//! (archived — the guard landed and is verified live).
//!
//! Each function answers one question — *"does my trigger fire on this call,
//! and if so what do I ship?"* — and answers nothing about ordering. Ordering
//! and corpus exclusivity belong to [`super::coordinator`].

use super::coordinator::{Emission, Emitted, PostCtx};
use crate::librarian::lifecycle::anchored::AnchoredEntry;
use crate::tools::guide_emit::{
    guide_block, guide_blocks_for, reminder_opener_block, subagent_opener_block, GuideDeliveryShape,
};
use crate::tools::guide_ledger::GuideLedger;

/// Engine `session-opener`. Fires whenever the bootstrap topic specifically is
/// absent from the ledger — not merely whenever the ledger is empty, which
/// diverges the moment `GuideLedger::re_arm` removes just that topic.
///
/// A SUBAGENT's call (`GuideLedger::caller_is_subagent`) gets the short body under its
/// own marker and `GuideDeliveryShape::Short`; it leaves the restart flag for the main
/// conversation. The first call after a server restart (`GuideLedger::take_reminder_pending`)
/// gets the reminder and `GuideDeliveryShape::Reminder`: the conversation survived, so the
/// model holds the guide. Every other call gets the whole guide, unchanged. All three stamp
/// the same bare topic key, so an explicit `get_guide("project-activation-bootstrap")` is
/// unaffected by which one shipped.
pub(crate) fn emit_session_opener(_ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted {
    let topic = crate::prompts::SESSION_OPENING_GUIDE;
    if ledger.contains(topic) {
        return Emitted::Declined;
    }
    if ledger.caller_is_subagent() {
        ledger.insert(topic.to_string());
        return Emitted::Claimed(Emission {
            hint: Some((topic.to_string(), GuideDeliveryShape::Short)),
            blocks: vec![subagent_opener_block(topic)],
            ..Default::default()
        });
    }
    if ledger.take_reminder_pending() {
        ledger.insert(topic.to_string());
        return Emitted::Claimed(Emission {
            hint: Some((topic.to_string(), GuideDeliveryShape::Reminder)),
            blocks: vec![reminder_opener_block(topic)],
            ..Default::default()
        });
    }
    match guide_block(topic) {
        Some(block) => {
            // The key is burned only once the block actually builds: an
            // unregistered or empty topic must not consume the slot on silence.
            ledger.insert(topic.to_string());
            Emitted::Claimed(Emission {
                hint: Some((topic.to_string(), GuideDeliveryShape::Whole)),
                blocks: vec![block],
                ..Default::default()
            })
        }
        // CLAIMED, not Declined. The pre-refactor `if/else` returned
        // `(None, Vec::new())` here rather than falling through to
        // guide-sections, and that fail-safe survives the move.
        None => Emitted::Claimed(Emission::default()),
    }
}

/// Engine `guide-sections`. Two ways to name a topic: the tool's own
/// `relevant_guide_topic` reads the RESULT and goes first because it encodes
/// what the call TOUCHED; `topic_declaring` asks which section was written for
/// this call's shape and is a fallthrough. Letting declarations win outright
/// would starve `tracker-conventions` as thoroughly as the old order starved
/// the sections — the same defect with the sign flipped.
///
/// One exception to "the first candidate goes first": a declaring topic that no
/// section serves for this call's shape would ship only its preamble, a pointer
/// and a minimum, while a later candidate has a section written for exactly this
/// shape. That topic is set aside while another candidate remains, and used only
/// if nothing else ships. Without it, `progressive-disclosure` (named first by the
/// adapter on a `doc` overflow, and declaring nothing for `doc.*`) would take the
/// call and the librarian section would wait for the next one.
pub(crate) fn emit_guide_sections(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted {
    use crate::prompts::guide_index::GUIDE_INDEX;

    /// Ship `topic` for this call, or `None` when `guide_blocks_for` ships nothing.
    fn deliver(topic: &str, ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Option<Emitted> {
        let (blocks, shape) = guide_blocks_for(topic, ctx.selector, ctx.value, ledger);
        // `shape.is_none()` iff `blocks.is_empty()` — every return path in
        // `guide_blocks_for` keeps the two in lockstep.
        shape.map(|shape| {
            Emitted::Claimed(Emission {
                hint: Some((topic.to_string(), shape)),
                blocks,
                ..Default::default()
            })
        })
    }

    let Some(content_topic) = ctx.content_topic else {
        return Emitted::Declined;
    };
    let mut candidates: Vec<&str> = vec![content_topic];
    if let Some(t) = GUIDE_INDEX.topic_declaring(ctx.selector, ctx.value) {
        if t != content_topic {
            candidates.push(t);
        }
    }
    let last = candidates.len() - 1;
    let mut preamble_only: Vec<&str> = Vec::new();
    for (i, topic) in candidates.into_iter().enumerate() {
        // `progressive-disclosure` is the one topic conditional on the
        // response actually overflowing — either the default path buffered a
        // large JSON, or the tool pre-buffered and returned an `output_id`.
        let should = match topic {
            "progressive-disclosure" => ctx.overflowing,
            _ => true,
        };
        if !should {
            continue;
        }
        if i < last
            && GUIDE_INDEX.declares(topic)
            && GUIDE_INDEX
                .match_sections(topic, ctx.selector, ctx.value)
                .is_empty()
        {
            preamble_only.push(topic);
            continue;
        }
        if let Some(emitted) = deliver(topic, ctx, ledger) {
            return emitted;
        }
    }
    for topic in preamble_only {
        if let Some(emitted) = deliver(topic, ctx, ledger) {
            return emitted;
        }
    }
    Emitted::Claimed(Emission::default())
}

/// Engine `operator-rules`. Append-only: it produces no hint, because the
/// primary block's single `_guide_hint` field belongs to the guide corpus.
///
/// A tool that opted out of `selector_key` declines rather than matching
/// everything. That is deliberate — a wildcard here would deliver every
/// triggered rule on every call from every un-opted-in tool.
pub(crate) fn emit_operator_rules(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted {
    if ctx.selector.is_none() {
        return Emitted::Declined;
    }
    let mut blocks = Vec::new();
    for r in crate::operator_rules::route::route(ctx.selector, ctx.value) {
        let key = crate::operator_rules::route::ledger_key(&r.id);
        // `contains` then `insert` rather than `insert`'s return value: a
        // repeat must not refresh the stamp `expire_idle`'s TTL reads, nor pay
        // `persist()`'s unconditional disk write, for a call delivering nothing.
        if ledger.contains(&key) {
            continue;
        }
        ledger.insert(key);
        blocks.push(crate::tools::guide_emit::trailing_block(format!(
            "<!-- operator-rule {} — delivered once this session for this call \
             shape; see docs/trackers/operator-rules.md -->\n{}",
            r.id, r.imperative
        )));
    }
    Emitted::Claimed(Emission {
        hint: None,
        blocks,
        ..Default::default()
    })
}

/// At most this many anchored entries per answer; the rest wait, unstamped, for the next call
/// that names the file.
pub(crate) const ANCHORED_SHOWN: usize = 3;

/// Engine `anchored-entries`. The live box entries anchored at the file the call names
/// (`PostCtx::anchored`, looked up by `call_content` before the ledger lock) arrive as one
/// trailing block, each once per ledger under `anchored:<box>/<collection>/<key>`, at most
/// [`ANCHORED_SHOWN`] per answer. Declines when no entry is left to show. Never sets a hint.
pub(crate) fn emit_anchored_entries(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted {
    let Some(path) = ctx.anchored_path else {
        return Emitted::Declined;
    };
    let fresh: Vec<(&AnchoredEntry, String)> = ctx
        .anchored
        .iter()
        .map(|e| (e, format!("anchored:{}/{}", e.box_key, e.key)))
        .filter(|(_, key)| !ledger.contains(key))
        .collect();
    if fresh.is_empty() {
        return Emitted::Declined;
    }
    let mut text = format!(
        "<!-- box entries anchored at {path}, once per agent; \
         read one: codescout box <box> show <key> --full -->"
    );
    for (e, key) in fresh.iter().take(ANCHORED_SHOWN) {
        ledger.insert(key.clone());
        text.push_str(&format!("\n- {} {}: {}", e.box_key, e.key, e.title));
    }
    let rest = fresh.len().saturating_sub(ANCHORED_SHOWN);
    if rest > 0 {
        text.push_str(&format!(
            "\n+{rest} more arrive on the next call that names this file"
        ));
    }
    Emitted::Claimed(Emission {
        hint: None,
        blocks: vec![crate::tools::guide_emit::trailing_block(text)],
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmcp::model::Content;
    use serde_json::json;

    fn ctx<'a>(value: &'a serde_json::Value, sel: Option<&'a str>) -> PostCtx<'a> {
        PostCtx {
            selector: sel,
            value,
            content_topic: None,
            overflowing: false,
            anchored_path: None,
            anchored: &[],
        }
    }

    #[test]
    fn a_subagent_caller_gets_the_short_block_with_the_short_shape() {
        // The shape is what keeps `_guide_hint` from saying "do not re-call get_guide"
        // beside a body that tells the reader to fetch the full guide (context-injection-
        // session-log F-20). A `Whole` shape here, with the short block, would pass every
        // marker assertion in `guide_hint_tests`.
        let mut ledger = GuideLedger::default();
        ledger.set_caller_is_subagent(true);
        let v = json!({});
        let topic = crate::prompts::SESSION_OPENING_GUIDE;

        let Emitted::Claimed(got) = emit_session_opener(&ctx(&v, Some("t.a")), &mut ledger) else {
            panic!("a subagent's first call must open the session");
        };
        let (hint_topic, shape) = got.hint.expect("the opener must produce a hint");
        assert_eq!(hint_topic, topic);
        assert!(
            matches!(shape, GuideDeliveryShape::Short),
            "a subagent's opener must report the Short shape"
        );
        let text = got.blocks[0]
            .as_text()
            .map(|t| t.text.clone())
            .expect("text block");
        let short = subagent_opener_block(topic)
            .as_text()
            .map(|t| t.text.clone())
            .unwrap();
        assert_eq!(text, short);
        assert!(
            ledger.contains(topic),
            "the short form stamps the same bare topic key as the whole one"
        );
    }

    #[test]
    fn a_restart_gets_the_reminder_once_not_the_whole_guide() {
        let mut ledger = GuideLedger::default();
        ledger.set_reminder_pending(true);
        let v = json!({});
        let topic = crate::prompts::SESSION_OPENING_GUIDE;

        let Emitted::Claimed(got) = emit_session_opener(&ctx(&v, Some("t.a")), &mut ledger) else {
            panic!("the first call after a restart must open the session");
        };
        let (hint_topic, shape) = got.hint.expect("the opener must produce a hint");
        assert_eq!(hint_topic, topic);
        assert!(
            matches!(shape, GuideDeliveryShape::Reminder),
            "a restart's opener must report the Reminder shape, distinct from Whole and Short"
        );
        let text = got.blocks[0]
            .as_text()
            .map(|t| t.text.clone())
            .expect("text block");
        assert_eq!(
            text,
            reminder_opener_block(topic).as_text().unwrap().text,
            "the block is the reminder under its own marker"
        );
        assert!(
            text.contains("memory(action=\"list\")"),
            "the reminder names the first step: {text}"
        );
        assert!(
            !text.contains("## Verify at the bytes"),
            "the whole guide must not ship with the reminder"
        );
        assert!(ledger.contains(topic), "the reminder stamps the bare topic");
        assert!(
            matches!(
                emit_session_opener(&ctx(&v, Some("t.a")), &mut ledger),
                Emitted::Declined
            ),
            "the reminder ships once"
        );
    }

    #[test]
    fn a_subagent_still_gets_the_short_body_when_a_restart_is_flagged() {
        // A subagent works on its own adopted ledger, so the parent's flag is untouched; the
        // emitter's part is to answer a subagent with the short body, never the reminder.
        let mut ledger = GuideLedger::default();
        ledger.set_reminder_pending(true);
        ledger.set_caller_is_subagent(true);
        let v = json!({});

        let Emitted::Claimed(got) = emit_session_opener(&ctx(&v, Some("t.a")), &mut ledger) else {
            panic!("a subagent's first call must open the session");
        };
        assert!(matches!(
            got.hint.expect("hint").1,
            GuideDeliveryShape::Short
        ));
    }

    #[test]
    fn the_opener_declines_once_its_topic_is_stamped() {
        let mut ledger = GuideLedger::default();
        let v = json!({});
        let topic = crate::prompts::SESSION_OPENING_GUIDE;

        let Emitted::Claimed(first) = emit_session_opener(&ctx(&v, Some("t.a")), &mut ledger)
        else {
            panic!("the opener must claim on its first call");
        };
        let (hint_topic, shape) = first.hint.expect("the opener must produce a hint");
        assert_eq!(
            hint_topic, topic,
            "the hint must name the opener's own bare topic, not a section key"
        );
        assert!(
            matches!(shape, GuideDeliveryShape::Whole),
            "the opener always delivers Whole, never a section shape"
        );
        assert_eq!(first.blocks.len(), 1, "got {} block(s)", first.blocks.len());
        let got_text = first.blocks[0]
            .as_text()
            .map(|t| t.text.clone())
            .expect("the opener's block must be text content");
        let want_text = guide_block(topic)
            .and_then(|b| b.as_text().map(|t| t.text.clone()))
            .expect("the opener's own topic must be registered and text-shaped");
        assert_eq!(
            got_text, want_text,
            "the opener's block must be exactly guide_block(topic)'s bytes"
        );

        assert!(matches!(
            emit_session_opener(&ctx(&v, Some("t.a")), &mut ledger),
            Emitted::Declined
        ));
    }

    /// Not a restatement of the opener test: this asserts the ledger key is
    /// the BARE topic name. Keying it finer would desync the trigger from what
    /// `GuideLedger::re_arm` re-arms, which no delivery assertion can see.
    #[test]
    fn the_opener_stamps_the_bare_topic_name() {
        let mut ledger = GuideLedger::default();
        let v = json!({});
        let _ = emit_session_opener(&ctx(&v, Some("t.a")), &mut ledger);
        assert!(ledger.contains(crate::prompts::SESSION_OPENING_GUIDE));
    }

    #[test]
    fn guide_sections_declines_when_the_tool_names_no_topic() {
        let v = json!({});
        assert!(matches!(
            emit_guide_sections(&ctx(&v, Some("t.a")), &mut GuideLedger::default()),
            Emitted::Declined
        ));
    }

    /// `progressive-disclosure` is gated on overflow. With `overflowing:
    /// false` the candidate is skipped, so the emitter claims and ships
    /// nothing — the topic must NOT arrive on a small response.
    #[test]
    fn progressive_disclosure_is_withheld_when_nothing_overflowed() {
        let v = json!({});
        let mut c = ctx(&v, Some("t.a"));
        c.content_topic = Some("progressive-disclosure");
        let Emitted::Claimed(e) = emit_guide_sections(&c, &mut GuideLedger::default()) else {
            panic!("a named content topic must claim");
        };
        assert!(e.is_empty(), "got {} block(s)", e.blocks.len());
    }

    #[test]
    fn progressive_disclosure_ships_when_the_response_overflowed() {
        let v = json!({});
        let mut c = ctx(&v, Some("t.a"));
        c.content_topic = Some("progressive-disclosure");
        c.overflowing = true;
        let Emitted::Claimed(e) = emit_guide_sections(&c, &mut GuideLedger::default()) else {
            panic!("a named content topic must claim");
        };
        assert!(!e.is_empty(), "the overflow path must deliver the topic");
        let (hint_topic, shape) = e.hint.expect("the overflow path must hint its own topic");
        // Inert in one direction, deliberately: this fixture's `content_topic` IS
        // "progressive-disclosure", so the assertion cannot separate `topic` from
        // `content_topic` — a mutation swapping one for the other passes. What it
        // does catch is a dropped or hardcoded-wrong hint, which was the named gap.
        // The separating case is the `topic_declaring` fallthrough, which this
        // module does not yet cover.
        assert_eq!(
            hint_topic, "progressive-disclosure",
            "the hint must name the delivered topic, and must not be dropped"
        );
        assert!(
            matches!(shape, GuideDeliveryShape::Preamble),
            "progressive-disclosure declares sections, and no section serves `t.a`, so an \
             overflow from it ships the preamble"
        );
    }

    /// Review of 281ff16b3, Important 2. A `doc` or `librarian` overflow names this topic first
    /// (the adapter routes there on overflow) while the librarian topic declares the call's
    /// shape. `progressive-disclosure` declares nothing for `doc.get`, so on its own it would
    /// ship only the preamble, and a later candidate's section would wait for the next call.
    /// A topic that would ship only its preamble yields to a candidate that ships a section;
    /// the preamble still ships once nothing else will.
    #[test]
    fn a_doc_overflow_ships_its_librarian_section_before_the_overflow_preamble() {
        let v = json!({});
        let mut c = ctx(&v, Some("doc.get"));
        c.content_topic = Some("progressive-disclosure");
        c.overflowing = true;
        let mut ledger = GuideLedger::default();

        let Emitted::Claimed(first) = emit_guide_sections(&c, &mut ledger) else {
            panic!("an overflow with a named content topic must claim");
        };
        let (topic, shape) = first.hint.expect("the first overflow must ship something");
        assert_eq!(topic, "librarian", "the declared section comes first");
        assert!(matches!(shape, GuideDeliveryShape::Section));

        let Emitted::Claimed(second) = emit_guide_sections(&c, &mut ledger) else {
            panic!("an overflow with a named content topic must claim");
        };
        let (topic, shape) = second
            .hint
            .expect("with the section spent, the overflow preamble ships");
        assert_eq!(topic, "progressive-disclosure");
        assert!(matches!(shape, GuideDeliveryShape::Preamble));

        let Emitted::Claimed(third) = emit_guide_sections(&c, &mut ledger) else {
            panic!("an overflow with a named content topic must claim");
        };
        assert!(third.is_empty(), "both are spent: nothing more ships");
    }

    /// An overflow from a tool the topic names ships its sections, not the whole guide.
    #[test]
    fn an_overflow_from_grep_is_delivered_as_sections() {
        let v = json!({});
        let mut c = ctx(&v, Some("grep"));
        c.content_topic = Some("progressive-disclosure");
        c.overflowing = true;
        let Emitted::Claimed(e) = emit_guide_sections(&c, &mut GuideLedger::default()) else {
            panic!("a named content topic must claim");
        };
        let (hint_topic, shape) = e.hint.expect("the overflow path must hint its own topic");
        assert_eq!(hint_topic, "progressive-disclosure");
        assert!(
            matches!(shape, GuideDeliveryShape::Section),
            "an overflow from `grep` must ship sections"
        );
        assert_eq!(
            e.blocks.len(),
            2,
            "the two core sections, got {}",
            e.blocks.len()
        );
    }

    #[test]
    fn operator_rules_declines_for_a_tool_that_opted_out_of_selector_key() {
        let v = json!({"status": "ok"});
        assert!(matches!(
            emit_operator_rules(&ctx(&v, None), &mut GuideLedger::default()),
            Emitted::Declined
        ));
    }

    /// OP-3 declares `**Serves:** memory.write` in the shipped ledger.
    #[test]
    fn operator_rules_delivers_a_matching_rule_once_then_dedups() {
        let mut ledger = GuideLedger::default();
        let v = json!({"status": "ok"});
        let Emitted::Claimed(first) =
            emit_operator_rules(&ctx(&v, Some("memory.write")), &mut ledger)
        else {
            panic!("a selector-bearing call must claim")
        };
        assert_eq!(first.blocks.len(), 1, "OP-3 must route on memory.write");
        let text = first.blocks[0]
            .as_text()
            .map(|t| t.text.clone())
            .expect("the rule block must be text content");
        // The wrapper is pinned against a literal, not re-derived from the same
        // `format!` — a re-derivation is monotone under any change to that string.
        // Same idiom, same reason, as `guide_block`'s wrapper at `src/server.rs`.
        // The imperative is left free: it is OP-3's shipped text, and coupling an
        // engine test to a rule's wording would red on a legitimate rule edit.
        let (wrapper, imperative) = text
            .strip_prefix('\n')
            .expect("the block opens with the newline that puts it on a line of its own")
            .split_once('\n')
            .expect("the block is a wrapper comment, a newline, then the imperative");
        assert_eq!(
            wrapper,
            "<!-- operator-rule OP-3 — delivered once this session for this call \
             shape; see docs/trackers/operator-rules.md -->",
            "the wrapper comment must survive byte-for-byte for Plan 3"
        );
        assert!(
            !imperative.is_empty(),
            "the imperative must follow the wrapper; got {text:?}"
        );
        assert!(first.hint.is_none(), "the rule corpus owns no _guide_hint");

        let Emitted::Claimed(second) =
            emit_operator_rules(&ctx(&v, Some("memory.write")), &mut ledger)
        else {
            panic!("a selector-bearing call must claim")
        };
        assert!(
            second.is_empty(),
            "a delivered rule must not fire twice in a session"
        );
    }

    /// An operator-rule block is appended behind the tool's own block, so a client that
    /// lays the blocks end to end would put `<!-- operator-rule` on the tool's last line.
    /// docs/issues/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
    #[test]
    fn an_operator_rule_block_starts_on_its_own_line() {
        let v = json!({"status": "ok"});
        let Emitted::Claimed(e) =
            emit_operator_rules(&ctx(&v, Some("memory.write")), &mut GuideLedger::default())
        else {
            panic!("a selector-bearing call must claim")
        };
        assert_eq!(e.blocks.len(), 1, "premise: OP-3 routes on memory.write");
        let mut reply = vec![Content::text("{\n  \"status\": \"ok\"\n}")];
        reply.extend(e.blocks);
        assert!(
            crate::tools::guide_emit::seam_defects(&reply).is_empty(),
            "{:?}",
            crate::tools::guide_emit::seam_defects(&reply)
        );
    }

    // ---- anchored-entries ----

    fn anchored(n: usize) -> Vec<AnchoredEntry> {
        (1..=n)
            .map(|i| AnchoredEntry {
                box_key: "laws".to_string(),
                key: format!("e{i:02}"),
                title: format!("Title {i}"),
            })
            .collect()
    }

    fn anchored_ctx<'a>(value: &'a serde_json::Value, entries: &'a [AnchoredEntry]) -> PostCtx<'a> {
        let mut c = ctx(value, Some("read_file"));
        c.anchored_path = Some("src/a.rs");
        c.anchored = entries;
        c
    }

    /// The one block's text, or a panic naming what came back instead.
    fn anchored_text(e: Emitted) -> String {
        let Emitted::Claimed(e) = e else {
            panic!("expected a claim, got Declined");
        };
        assert!(e.hint.is_none(), "the anchored engine never sets a hint");
        assert_eq!(e.blocks.len(), 1, "one trailing block per answer");
        e.blocks[0].as_text().map(|t| t.text.clone()).unwrap()
    }

    const ANCHORED_HEADER: &str = "<!-- box entries anchored at src/a.rs, once per agent; \
                               read one: codescout box <box> show <key> --full -->";

    #[test]
    fn anchored_entries_are_delivered_once_per_ledger() {
        let v = json!({});
        let entries = anchored(2);
        let mut ledger = GuideLedger::default();
        let text = anchored_text(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut ledger,
        ));
        assert_eq!(
            text,
            format!("\n{ANCHORED_HEADER}\n- laws e01: Title 1\n- laws e02: Title 2")
        );
        assert!(ledger.contains("anchored:laws/e01"));
        assert!(ledger.contains("anchored:laws/e02"));
        assert!(matches!(
            emit_anchored_entries(&anchored_ctx(&v, &entries), &mut ledger),
            Emitted::Declined
        ));
    }

    #[test]
    fn five_anchored_entries_give_three_lines_then_two() {
        let v = json!({});
        let entries = anchored(5);
        let mut ledger = GuideLedger::default();
        let first = anchored_text(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut ledger,
        ));
        assert_eq!(
            first,
            format!(
                "\n{ANCHORED_HEADER}\n- laws e01: Title 1\n- laws e02: Title 2\n\
             - laws e03: Title 3\n+2 more arrive on the next call that names this file"
            )
        );
        assert!(
            !ledger.contains("anchored:laws/e04"),
            "an entry not shown must not be stamped"
        );
        let second = anchored_text(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut ledger,
        ));
        assert_eq!(
            second,
            format!("\n{ANCHORED_HEADER}\n- laws e04: Title 4\n- laws e05: Title 5")
        );
        assert!(matches!(
            emit_anchored_entries(&anchored_ctx(&v, &entries), &mut ledger),
            Emitted::Declined
        ));
    }

    /// Review focus 4: 20 entries on one file (20 is the most entries the replay delivered to one
    /// pair; today no file holds more than 4) drain 3 at a time.
    #[test]
    fn twenty_anchored_entries_drain_three_at_a_time() {
        let v = json!({});
        let entries = anchored(20);
        let mut ledger = GuideLedger::default();
        let mut rests = Vec::new();
        let mut shown = 0;
        // Bounded: an engine that stopped consulting the ledger would never decline.
        for _ in 0..=entries.len() {
            match emit_anchored_entries(&anchored_ctx(&v, &entries), &mut ledger) {
                Emitted::Declined => break,
                e => {
                    let text = anchored_text(e);
                    shown += text.lines().filter(|l| l.starts_with("- laws ")).count();
                    rests.push(
                        text.lines()
                            .find_map(|l| l.strip_prefix('+'))
                            .and_then(|l| l.split(' ').next())
                            .map(|n| n.parse::<usize>().unwrap()),
                    );
                }
            }
        }
        assert_eq!(shown, 20);
        assert_eq!(
            rests,
            [17, 14, 11, 8, 5, 2]
                .into_iter()
                .map(Some)
                .chain([None])
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_second_ledger_gets_the_lines_again() {
        let v = json!({});
        let entries = anchored(2);
        let mut parent = GuideLedger::default();
        let mut subagent = GuideLedger::default();
        subagent.set_caller_is_subagent(true);
        let a = anchored_text(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut parent,
        ));
        let b = anchored_text(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut subagent,
        ));
        assert_eq!(a, b);
        assert!(a.contains("- laws e02: Title 2"));
    }

    #[test]
    fn no_anchored_entries_is_declined_and_leaves_no_record() {
        let v = json!({});
        let mut c = ctx(&v, None);
        c.anchored_path = Some("src/a.rs");
        // The opener is spent, so the only engine that could deliver is the anchored one.
        let mut ledger = GuideLedger::mid_session();
        assert!(matches!(
            emit_anchored_entries(&c, &mut ledger),
            Emitted::Declined
        ));
        let e = crate::engines::coordinator::run_post(&c, &mut ledger);
        assert!(e.deliveries.is_empty(), "{} deliveries", e.deliveries.len());
        assert!(e.blocks.is_empty());
    }

    #[test]
    fn the_anchored_block_starts_on_its_own_line() {
        let v = json!({"status": "ok"});
        let entries = anchored(1);
        let Emitted::Claimed(e) =
            emit_anchored_entries(&anchored_ctx(&v, &entries), &mut GuideLedger::default())
        else {
            panic!("an anchored entry must claim");
        };
        let mut reply = vec![Content::text("{\n  \"status\": \"ok\"\n}")];
        reply.extend(e.blocks);
        assert!(
            crate::tools::guide_emit::seam_defects(&reply).is_empty(),
            "{:?}",
            crate::tools::guide_emit::seam_defects(&reply)
        );
    }
}
