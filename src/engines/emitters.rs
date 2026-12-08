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
use crate::librarian::lifecycle::anchor::drift::DocDrift;
use crate::librarian::lifecycle::anchored::AnchoredEntry;
use crate::librarian::lifecycle::timeline::Reason;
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
/// section serves for this call's shape would ship its preamble. The preamble
/// is set aside while another candidate remains, and used only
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

/// The most bytes the documents block of one answer may take, its leading newline included. A
/// document whose path alone does not fit still arrives, on a line of its own.
// cap-class: NOT_A_CAP — bounds the documents hint block; the tool result it follows reaches the caller whole, and a document not shown arrives on the next call
pub(crate) const DOCS_BLOCK_MAX: usize = 400;

/// The most bytes of a document's title that the documents block keeps.
// cap-class: NOT_A_CAP — bounds the title text inside that hint; the document's path is always named whole
const DOCS_TITLE_MAX: usize = 50;

/// Engine `anchored-entries`. What rests on the file the call names (`PostCtx::anchored`, looked
/// up by `path_delivery::path_facts` before the ledger lock) arrives once per ledger, in up to two
/// trailing blocks. The live box entries come first, under `anchored:<box>/<collection>/<key>`, at most
/// [`ANCHORED_SHOWN`] and as many as fit within [`DOCS_BLOCK_MAX`] (at least one) per answer.
/// The live specs and plans come second, under `anchored:<doc path>`, as many as fit within
/// [`DOCS_BLOCK_MAX`] (at least one). An entry or document not shown is not stamped and arrives
/// on the next call that names the file. Declines when nothing is left to show. Never sets a hint.
pub(crate) fn emit_anchored_entries(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted {
    let Some(path) = ctx.anchored_path else {
        return Emitted::Declined;
    };
    let (documents, entries): (Vec<&AnchoredEntry>, Vec<&AnchoredEntry>) =
        ctx.anchored.iter().partition(|e| e.is_document());
    let fresh: Vec<(&AnchoredEntry, String)> = entries
        .into_iter()
        .map(|e| (e, format!("anchored:{}/{}", e.box_key, e.key)))
        .filter(|(_, key)| !ledger.contains(key))
        .collect();
    let fresh_docs: Vec<(&str, &str, String)> = documents
        .into_iter()
        .filter_map(|e| {
            let doc = e.doc.as_deref().filter(|d| *d != path)?;
            Some((doc, e.title.as_str(), format!("anchored:{doc}")))
        })
        .filter(|(_, _, key)| !ledger.contains(key))
        .collect();
    let mut blocks = Vec::new();
    if !fresh.is_empty() {
        let (text, shown) = entries_block_text(path, &fresh);
        for (_, key) in &fresh[..shown] {
            ledger.insert(key.clone());
        }
        blocks.push(crate::tools::guide_emit::trailing_block(text));
    }
    if !fresh_docs.is_empty() {
        let (text, shown) = documents_block_text(path, &fresh_docs);
        for (_, _, key) in &fresh_docs[..shown] {
            ledger.insert(key.clone());
        }
        blocks.push(crate::tools::guide_emit::trailing_block(text));
    }
    if blocks.is_empty() {
        return Emitted::Declined;
    }
    Emitted::Claimed(Emission {
        hint: None,
        blocks,
        ..Default::default()
    })
}

/// The text of the box-entries block for `path` and how many of `entries` it shows. Shows at most
/// [`ANCHORED_SHOWN`] entries and as many as fit within [`DOCS_BLOCK_MAX`] (including the leading
/// newline added by `trailing_block` and any `+N more` line), and at least one. A title is cut to
/// [`DOCS_TITLE_MAX`]. When even the first entry does not fit, its line keeps the whole
/// `{box_key} {key}` (a cut key names no entry) and a title cut to the room left, or no title
/// when less than 8 bytes are left.
fn entries_block_text(path: &str, entries: &[(&AnchoredEntry, String)]) -> (String, usize) {
    let head = format!(
        "<!-- box entries anchored at {path}, once per agent; \
         read one: codescout box <box> show <key> --full -->"
    );
    let line = |(e, _): &(&AnchoredEntry, String)| {
        format!(
            "\n- {} {}: {}",
            e.box_key,
            e.key,
            cut_to(&e.title, DOCS_TITLE_MAX)
        )
    };
    let compose = |n: usize| {
        let mut text = head.clone();
        for item in &entries[..n] {
            text.push_str(&line(item));
        }
        if n < entries.len() {
            text.push_str(&format!(
                "\n+{} more arrive on the next call that names this file",
                entries.len() - n
            ));
        }
        text
    };
    let max_n = entries.len().min(ANCHORED_SHOWN);
    for n in (1..=max_n).rev() {
        let text = compose(n);
        // `trailing_block` puts one newline before the text; the limit counts it.
        if text.len() < DOCS_BLOCK_MAX {
            return (text, n);
        }
    }
    let more = if entries.len() > 1 {
        format!(
            "\n+{} more arrive on the next call that names this file",
            entries.len() - 1
        )
    } else {
        String::new()
    };
    let first = entries[0].0;
    let lead = format!("{head}\n- {} {}", first.box_key, first.key);
    // The leading newline of the block counts. A title is worth keeping from 8 bytes up.
    let room = DOCS_BLOCK_MAX.saturating_sub(1 + lead.len() + 2 + more.len());
    let mut text = if room >= 8 {
        format!("{lead}: {}", cut_to(&first.title, room))
    } else {
        lead
    };
    text.push_str(&more);
    (text, 1)
}

/// The text of the documents block for `path` and how many of `docs` (`(path, title, key)`) it
/// shows. It shows the most documents whose block, with the line that counts the rest, fits within
/// [`DOCS_BLOCK_MAX`], and at least one. A title is cut to [`DOCS_TITLE_MAX`]. When even the first
/// document does not fit, its line keeps the whole path (a cut path names no file) and a title cut
/// to the room left, or no title when less than 8 bytes are left.
fn documents_block_text(path: &str, docs: &[(&str, &str, String)]) -> (String, usize) {
    let head = format!(
        "<!-- documents that rest on {path}, once per agent. \
         If your change alters what one states, amend it in the same commit -->"
    );
    let line = |(doc, title, _): &(&str, &str, String)| {
        format!("\n- {doc}: {}", cut_to(title, DOCS_TITLE_MAX))
    };
    let compose = |n: usize| {
        let mut text = head.clone();
        for d in &docs[..n] {
            text.push_str(&line(d));
        }
        if n < docs.len() {
            text.push_str(&format!(
                "\n+{} more arrive on the next call that names this file",
                docs.len() - n
            ));
        }
        text
    };
    for n in (1..=docs.len()).rev() {
        let text = compose(n);
        // `trailing_block` puts one newline before the text; the limit counts it.
        if text.len() < DOCS_BLOCK_MAX {
            return (text, n);
        }
    }
    let more = if docs.len() > 1 {
        format!(
            "\n+{} more arrive on the next call that names this file",
            docs.len() - 1
        )
    } else {
        String::new()
    };
    let lead = format!("{head}\n- {}", docs[0].0);
    // The leading newline of the block counts. A title is worth keeping from 8 bytes up.
    let room = DOCS_BLOCK_MAX.saturating_sub(1 + lead.len() + 2 + more.len());
    let mut text = if room >= 8 {
        format!("{lead}: {}", cut_to(docs[0].1, room))
    } else {
        lead
    };
    text.push_str(&more);
    (text, 1)
}

/// A block is shorter than this many bytes, its leading newline included.
// cap-class: NOT_A_CAP — bounds the one-line stale-anchors hint block; the tool result it follows reaches the caller whole
pub(crate) const STALE_BLOCK_MAX: usize = 400;

/// Engine `stale-anchors`. The drift of the live spec or plan the call names
/// (`PostCtx::doc_drift`, judged by `path_delivery::path_facts` before the ledger lock) arrives as
/// one trailing block, once per ledger and per state of drift, under `stale-anchors:<doc>|<state>`
/// (`DocDrift::state`: the drifted targets, whether each is changed or gone, and the hash each
/// anchor stores). A later change of another anchor, a target that went from changed to gone, or
/// an anchor written again and changed again is a new state and shows again. Declines when the call names no
/// drifted document, or the ledger holds this state. Never sets a hint.
pub(crate) fn emit_stale_anchors(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted {
    let Some(drift) = ctx.doc_drift else {
        return Emitted::Declined;
    };
    if drift.reasons.is_empty() {
        return Emitted::Declined;
    }
    let key = format!("stale-anchors:{}|{}", drift.doc, drift.state);
    if ledger.contains(&key) {
        return Emitted::Declined;
    }
    ledger.insert(key);
    Emitted::Claimed(Emission {
        hint: None,
        blocks: vec![crate::tools::guide_emit::trailing_block(stale_block_text(
            drift,
        ))],
        ..Default::default()
    })
}

/// Engine `anchor-teach`. The live spec or plan that this call wrote and that has no anchors
/// (`PostCtx::doc_unanchored`, judged by `path_delivery::path_facts` before the ledger lock)
/// arrives as one trailing block that teaches `codescout anchors <doc> --anchor`, once per ledger and document,
/// under `anchor-teach:<doc>`. Declines when the call wrote no such document, or the ledger holds
/// this one. Never sets a hint.
pub(crate) fn emit_anchor_teach(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted {
    let Some(doc) = ctx.doc_unanchored else {
        return Emitted::Declined;
    };
    let key = format!("anchor-teach:{doc}");
    if ledger.contains(&key) {
        return Emitted::Declined;
    }
    ledger.insert(key);
    let text = format!(
        "<!-- this document has no anchors, once per agent. Anchor each symbol its mechanism \
         rests on: codescout anchors {doc} --anchor path#symbol (or path:line) -->"
    );
    Emitted::Claimed(Emission {
        hint: None,
        blocks: vec![crate::tools::guide_emit::trailing_block(text)],
        ..Default::default()
    })
}

/// The most bytes of a gone target's `why` that a `stale-anchors` block keeps.
// cap-class: NOT_A_CAP — bounds the reason text inside that hint; the gone target itself is always named
const STALE_WHY_MAX: usize = 60;

/// `s` cut to at most `max` bytes on a character boundary, with `…` where it was cut.
fn cut_to(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max.saturating_sub('…'.len_utf8());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

/// Item text is document text: `-->` would close the comment early and a line break would split
/// the block, so both are written out.
fn inline_text(s: &str) -> String {
    s.replace("-->", "-- >").replace(['\r', '\n'], " ")
}

/// The one line of a `stale-anchors` block. The document is named once, in the repair command. A
/// changed target is repaired by `--reaffirm`; a gone target cannot be re-hashed, so its line
/// names `--anchor`. The list keeps as many items as fit under [`STALE_BLOCK_MAX`] and counts the
/// rest as `+k more`; when not even the first item fits whole, it is cut so that the first target
/// is still named.
fn stale_block_text(drift: &DocDrift) -> String {
    let doc = &drift.doc;
    let n = drift.reasons.len();
    let items: Vec<String> = drift
        .reasons
        .iter()
        .filter_map(|r| match r {
            Reason::AnchorChanged { target, .. } => {
                Some(format!("{} changed", inline_text(target)))
            }
            Reason::AnchorGone { target, why } => Some(format!(
                "{} gone ({})",
                inline_text(target),
                cut_to(&inline_text(why), STALE_WHY_MAX)
            )),
            _ => None,
        })
        .collect();
    let head = format!(
        "\n<!-- {n} of {} anchors changed since written: ",
        drift.total
    );
    let repair = if drift
        .reasons
        .iter()
        .any(|r| matches!(r, Reason::AnchorGone { .. }))
    {
        "--anchor <targets> (a gone target needs a new one) -->"
    } else {
        "--reaffirm -->"
    };
    let tail = format!(
        ". Check them against the code before you build on this document; \
         then codescout anchors {doc} {repair}"
    );
    let compose = |list: &str| format!("{head}{list}{tail}");
    for shown in (1..=items.len()).rev() {
        let mut list = items[..shown].join("; ");
        if shown < items.len() {
            list.push_str(&format!("; +{} more", items.len() - shown));
        }
        let text = compose(&list);
        if text.len() < STALE_BLOCK_MAX {
            return text;
        }
    }
    // Not even the first item fits whole: cut it, if a useful part of it fits.
    let rest = if items.len() > 1 {
        format!("; +{} more", items.len() - 1)
    } else {
        String::new()
    };
    let room = (STALE_BLOCK_MAX - 1)
        .saturating_sub(compose("").len())
        .saturating_sub(rest.len());
    if room >= 24 {
        return compose(&format!("{}{rest}", cut_to(&items[0], room)));
    }
    compose(&format!("+{} more", items.len()))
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
            doc_drift: None,
            doc_unanchored: None,
        }
    }

    #[test]
    fn a_subagent_caller_gets_the_short_block_with_the_short_shape() {
        // The shape controls the primary hint as well as the separate body marker.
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
        assert!(
            !text.contains("returns the full guide."),
            "stale fetch instruction: {text}"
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

    /// CAP-18: a write answer is small, so the topic that explains `lines` and `checked` must not
    /// wait for an overflow, and it must arrive once per session.
    #[test]
    fn write_answers_ships_on_a_small_response_once() {
        let v = json!({"status": "ok", "lines": ["2-2"], "checked": []});
        let mut c = ctx(&v, Some("edit_file"));
        c.content_topic = Some("write-answers");
        let mut ledger = GuideLedger::default();
        let Emitted::Claimed(first) = emit_guide_sections(&c, &mut ledger) else {
            panic!("a named content topic must claim");
        };
        assert!(
            !first.is_empty(),
            "the first write call must deliver the topic"
        );
        let Emitted::Claimed(second) = emit_guide_sections(&c, &mut ledger) else {
            panic!("a named content topic must claim");
        };
        assert!(
            second.is_empty(),
            "the second write call must not repeat it"
        );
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
    /// docs/issues/archive/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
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
                doc: None,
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

    // ---- anchor-teach ----

    const TEACH_DOC: &str = "docs/superpowers/specs/s.md";

    fn teach_text(doc: &str) -> String {
        format!(
            "\n<!-- this document has no anchors, once per agent. Anchor each symbol its \
             mechanism rests on: codescout anchors {doc} --anchor path#symbol (or path:line) -->"
        )
    }

    fn teach_ctx<'a>(value: &'a serde_json::Value, doc: Option<&'a str>) -> PostCtx<'a> {
        let mut c = ctx(value, Some("edit_file"));
        c.doc_unanchored = doc;
        c
    }

    #[test]
    fn anchor_teach_is_delivered_once_per_document() {
        let v = json!({});
        let mut ledger = GuideLedger::default();
        let text = anchored_text(emit_anchor_teach(
            &teach_ctx(&v, Some(TEACH_DOC)),
            &mut ledger,
        ));
        assert_eq!(text, teach_text(TEACH_DOC));
        assert!(ledger.contains(&format!("anchor-teach:{TEACH_DOC}")));
        assert!(matches!(
            emit_anchor_teach(&teach_ctx(&v, Some(TEACH_DOC)), &mut ledger),
            Emitted::Declined
        ));
        let other = "docs/superpowers/plans/p.md";
        let text = anchored_text(emit_anchor_teach(&teach_ctx(&v, Some(other)), &mut ledger));
        assert_eq!(text, teach_text(other));
    }

    #[test]
    fn anchor_teach_declines_without_a_document() {
        let v = json!({});
        assert!(matches!(
            emit_anchor_teach(&teach_ctx(&v, None), &mut GuideLedger::default()),
            Emitted::Declined
        ));
    }

    #[test]
    fn anchor_teach_stays_within_four_hundred_bytes_for_a_long_path() {
        let v = json!({});
        let doc = format!("docs/superpowers/specs/{}.md", "p".repeat(200));
        let text = anchored_text(emit_anchor_teach(
            &teach_ctx(&v, Some(&doc)),
            &mut GuideLedger::default(),
        ));
        assert!(text.len() <= 400, "{} bytes", text.len());
        assert!(text.contains(&doc), "the whole path is named");
    }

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

    #[test]
    fn three_box_entries_with_long_titles_stay_under_the_block_limit_and_drain() {
        let v = json!({});
        let entries: Vec<AnchoredEntry> = (1..=3)
            .map(|i| AnchoredEntry {
                box_key: "quality/bugs".to_string(),
                key: format!(
                    "2026-11-29-long-slug-entry-{i}-with-enough-words-to-exceed-400-bytes"
                ),
                title: format!(
                    "Entry {i} has a very long title that explains the whole failure mode in detail \
                     and would easily overflow the 400-byte budget if left uncut"
                ),
                doc: None,
            })
            .collect();
        let mut ledger = GuideLedger::default();
        let mut seen = Vec::new();
        for _ in 0..5 {
            match emit_anchored_entries(&anchored_ctx(&v, &entries), &mut ledger) {
                Emitted::Claimed(e) => {
                    let text = e.blocks[0].as_text().unwrap().text.clone();
                    assert!(
                        text.len() <= DOCS_BLOCK_MAX,
                        "box block exceeded {DOCS_BLOCK_MAX} bytes ({} B):\n{text}",
                        text.len()
                    );
                    for line in text.lines().filter(|l| l.starts_with("- ")) {
                        assert!(line.ends_with('…'), "long title should be cut: {line}");
                        seen.push(line.to_string());
                    }
                }
                Emitted::Declined => break,
            }
        }
        assert_eq!(seen.len(), 3, "every entry must eventually drain: {seen:?}");
        assert!(matches!(
            emit_anchored_entries(&anchored_ctx(&v, &entries), &mut ledger),
            Emitted::Declined
        ));
    }

    #[test]
    fn a_box_entry_whose_key_exceeds_the_block_keeps_its_whole_key_and_drops_its_title() {
        let v = json!({});
        let long_key = format!("2026-11-29-{}", "k".repeat(290));
        let entries = vec![AnchoredEntry {
            box_key: "quality/bugs".to_string(),
            key: long_key.clone(),
            title: "Should be dropped when no room remains".to_string(),
            doc: None,
        }];
        let text = anchored_text(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut GuideLedger::default(),
        ));
        assert!(
            text.contains(&format!("\n- quality/bugs {long_key}")),
            "key must never be cut: {text}"
        );
        assert!(
            !text.contains("Should be dropped"),
            "title should be dropped when < 8 bytes remain: {text}"
        );
    }

    // ---- anchored-entries: the documents block ----

    fn documents_titled(n: usize, title: &str) -> Vec<AnchoredEntry> {
        (1..=n)
            .map(|i| AnchoredEntry::document(&format!("docs/superpowers/specs/d{i:02}.md"), title))
            .collect()
    }

    fn documents(n: usize) -> Vec<AnchoredEntry> {
        (1..=n)
            .map(|i| {
                AnchoredEntry::document(
                    &format!("docs/superpowers/specs/d{i:02}.md"),
                    &format!("Spec {i:02}"),
                )
            })
            .collect()
    }

    /// The text of every trailing block, or a panic on `Declined`.
    fn block_texts(e: Emitted) -> Vec<String> {
        let Emitted::Claimed(e) = e else {
            panic!("expected a claim, got Declined");
        };
        assert!(e.hint.is_none(), "the anchored engine never sets a hint");
        e.blocks
            .iter()
            .map(|b| b.as_text().map(|t| t.text.clone()).unwrap())
            .collect()
    }

    const DOCS_HEADER: &str = "<!-- documents that rest on src/a.rs, once per agent. \
                               If your change alters what one states, amend it in the same commit -->";

    #[test]
    fn a_document_arrives_in_its_own_block_after_the_box_block() {
        let v = json!({});
        let mut entries = anchored(1);
        entries.extend(documents(1));
        let mut ledger = GuideLedger::default();
        let blocks = block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut ledger,
        ));
        assert_eq!(
            blocks,
            [
                format!("\n{ANCHORED_HEADER}\n- laws e01: Title 1"),
                format!("\n{DOCS_HEADER}\n- docs/superpowers/specs/d01.md: Spec 01"),
            ]
        );
        assert!(ledger.contains("anchored:laws/e01"));
        assert!(ledger.contains("anchored:docs/superpowers/specs/d01.md"));
    }

    #[test]
    fn a_document_is_shown_once_per_ledger() {
        let v = json!({});
        let mut entries = documents(1);
        let mut ledger = GuideLedger::default();
        block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut ledger,
        ));
        assert!(matches!(
            emit_anchored_entries(&anchored_ctx(&v, &entries), &mut ledger),
            Emitted::Declined
        ));
        entries.push(AnchoredEntry::document(
            "docs/superpowers/plans/p.md",
            "Plan",
        ));
        let blocks = block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut ledger,
        ));
        assert_eq!(
            blocks,
            [format!(
                "\n{DOCS_HEADER}\n- docs/superpowers/plans/p.md: Plan"
            )]
        );
    }

    #[test]
    fn only_documents_give_one_block_and_no_box_block() {
        let v = json!({});
        let entries = documents(1);
        let mut ledger = GuideLedger::default();
        let blocks = block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut ledger,
        ));
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].starts_with("\n<!-- documents that rest on"));
    }

    #[test]
    fn a_crowd_of_documents_stays_within_the_block_and_drains() {
        let v = json!({});
        let entries = documents_titled(8, &"t".repeat(60));
        let mut ledger = GuideLedger::default();
        let mut shown = 0;
        for round in 0..8 {
            let Emitted::Claimed(_) =
                emit_anchored_entries(&anchored_ctx(&v, &entries), &mut GuideLedger::default())
            else {
                panic!("a fresh ledger must claim");
            };
            let e = emit_anchored_entries(&anchored_ctx(&v, &entries), &mut ledger);
            if matches!(e, Emitted::Declined) {
                break;
            }
            let blocks = block_texts(e);
            assert_eq!(blocks.len(), 1, "round {round}");
            assert!(
                blocks[0].len() <= DOCS_BLOCK_MAX,
                "round {round}: {} bytes",
                blocks[0].len()
            );
            let lines = blocks[0].lines().filter(|l| l.starts_with("- ")).count();
            assert!(lines >= 1, "round {round}: at least one document");
            shown += lines;
            let stamped = (1..=8)
                .filter(|i| ledger.contains(&format!("anchored:docs/superpowers/specs/d{i:02}.md")))
                .count();
            assert_eq!(stamped, shown, "only a shown document is stamped");
        }
        assert_eq!(shown, 8, "every document arrives in the end");
        assert!(matches!(
            emit_anchored_entries(&anchored_ctx(&v, &entries), &mut ledger),
            Emitted::Declined
        ));
    }

    #[test]
    fn a_crowd_block_says_how_many_are_left() {
        let v = json!({});
        let entries = documents_titled(8, &"t".repeat(60));
        let blocks = block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut GuideLedger::default(),
        ));
        assert!(
            blocks[0].contains("more arrive on the next call that names this file"),
            "{}",
            blocks[0]
        );
    }

    #[test]
    fn a_long_title_is_cut() {
        let v = json!({});
        let entries = documents_titled(1, &"x".repeat(200));
        let blocks = block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut GuideLedger::default(),
        ));
        let line = blocks[0].lines().last().unwrap();
        let title = line.split_once(": ").unwrap().1;
        assert!(title.len() <= DOCS_TITLE_MAX, "{title:?}");
        assert!(title.ends_with('…'), "{title:?}");
    }

    #[test]
    fn a_title_is_cut_to_the_room_left_when_the_path_leaves_little() {
        let v = json!({});
        let path = format!("docs/superpowers/specs/{}.md", "p".repeat(203));
        let entries = vec![AnchoredEntry::document(&path, &"x".repeat(100))];
        let blocks = block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut GuideLedger::default(),
        ));
        assert!(
            blocks[0].len() <= DOCS_BLOCK_MAX,
            "{} bytes",
            blocks[0].len()
        );
        assert!(
            blocks[0].contains(&format!("\n- {path}: ")),
            "{}",
            blocks[0]
        );
        let title = blocks[0]
            .lines()
            .last()
            .unwrap()
            .split_once(": ")
            .unwrap()
            .1;
        assert!(title.len() >= 8 && title.ends_with('…'), "{title:?}");
    }

    #[test]
    fn a_document_is_not_pushed_at_the_call_that_names_it() {
        let v = json!({});
        let entries = documents(1);
        let mut c = anchored_ctx(&v, &entries);
        c.anchored_path = Some("docs/superpowers/specs/d01.md");
        let mut ledger = GuideLedger::default();
        assert!(matches!(
            emit_anchored_entries(&c, &mut ledger),
            Emitted::Declined
        ));
        assert!(!ledger.contains("anchored:docs/superpowers/specs/d01.md"));
    }

    #[test]
    fn two_documents_with_long_titles_arrive_in_one_block() {
        let v = json!({});
        let entries: Vec<AnchoredEntry> = ["a", "b"]
            .iter()
            .map(|n| {
                AnchoredEntry::document(&format!("docs/superpowers/specs/{n}.md"), &"t".repeat(50))
            })
            .collect();
        assert_eq!(entries[0].doc.as_deref().unwrap().len(), 27);
        let blocks = block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut GuideLedger::default(),
        ));
        assert_eq!(blocks.len(), 1);
        assert!(
            blocks[0].len() <= DOCS_BLOCK_MAX,
            "{} bytes",
            blocks[0].len()
        );
        assert!(blocks[0].contains("specs/a.md") && blocks[0].contains("specs/b.md"));
        assert!(!blocks[0].contains("more arrive"));
    }

    #[test]
    fn a_document_whose_path_alone_exceeds_the_block_keeps_its_whole_path_and_loses_its_title() {
        let v = json!({});
        let path = format!("docs/superpowers/specs/{}.md", "p".repeat(300));
        let entries = vec![AnchoredEntry::document(&path, "A title")];
        let mut ledger = GuideLedger::default();
        let blocks = block_texts(emit_anchored_entries(
            &anchored_ctx(&v, &entries),
            &mut ledger,
        ));
        assert!(
            blocks[0].contains(&format!("\n- {path}")),
            "a cut path names no file"
        );
        assert!(!blocks[0].contains("A title"), "the title is what goes");
        assert!(ledger.contains(&format!("anchored:{path}")));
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
        // `run_post` skips every path engine, so the declined path runs through them directly.
        let e = crate::engines::coordinator::run_post_in(
            crate::engines::ENGINES
                .iter()
                .filter(|e| e.key == crate::engines::RetrievalKey::Path),
            &c,
            &mut ledger,
        );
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

    // ---- stale-anchors ----

    const SPEC: &str = "docs/superpowers/specs/s.md";

    fn changed(t: &str) -> Reason {
        Reason::AnchorChanged {
            target: t.to_string(),
            uncommitted: false,
        }
    }

    fn gone(t: &str, why: &str) -> Reason {
        Reason::AnchorGone {
            target: t.to_string(),
            why: why.to_string(),
        }
    }

    fn drift(total: usize, reasons: Vec<Reason>) -> DocDrift {
        let mut targets: Vec<&str> = reasons
            .iter()
            .filter_map(|r| match r {
                Reason::AnchorChanged { target, .. } | Reason::AnchorGone { target, .. } => {
                    Some(target.as_str())
                }
                _ => None,
            })
            .collect();
        targets.sort_unstable();
        let state = targets.join(",");
        DocDrift {
            doc: SPEC.to_string(),
            total,
            reasons,
            state,
        }
    }

    fn stale_ctx<'a>(value: &'a serde_json::Value, d: &'a DocDrift) -> PostCtx<'a> {
        let mut c = ctx(value, Some("read_file"));
        c.doc_drift = Some(d);
        c
    }

    /// The one block's text, or a panic naming what came back instead.
    fn stale_text(e: Emitted) -> String {
        let Emitted::Claimed(e) = e else {
            panic!("expected a claim, got Declined");
        };
        assert!(
            e.hint.is_none(),
            "the stale-anchors engine never sets a hint"
        );
        assert_eq!(e.blocks.len(), 1, "one trailing block per answer");
        e.blocks[0].as_text().map(|t| t.text.clone()).unwrap()
    }

    #[test]
    fn a_changed_target_gives_the_reaffirm_line() {
        let v = json!({});
        let d = drift(3, vec![changed("src/a.rs#f")]);
        let text = stale_text(emit_stale_anchors(
            &stale_ctx(&v, &d),
            &mut GuideLedger::default(),
        ));
        assert_eq!(
            text,
            "\n<!-- 1 of 3 anchors changed since written: \
             src/a.rs#f changed. Check them against the code before you build on this \
             document; then codescout anchors docs/superpowers/specs/s.md --reaffirm -->"
        );
    }

    #[test]
    fn a_gone_target_gives_the_anchor_line_with_its_why() {
        let v = json!({});
        let d = drift(
            3,
            vec![changed("src/a.rs#f"), gone("src/a.rs#g", "no symbol g")],
        );
        let text = stale_text(emit_stale_anchors(
            &stale_ctx(&v, &d),
            &mut GuideLedger::default(),
        ));
        assert!(
            text.contains(
                "2 of 3 anchors changed since written: src/a.rs#f changed; src/a.rs#g gone (no symbol g)."
            ),
            "{text}"
        );
        assert!(
            text.ends_with(
                "codescout anchors docs/superpowers/specs/s.md --anchor <targets> \
                 (a gone target needs a new one) -->"
            ),
            "{text}"
        );
        assert!(!text.contains("--reaffirm"), "{text}");
    }

    #[test]
    fn no_drift_declines() {
        let v = json!({});
        assert!(matches!(
            emit_stale_anchors(&ctx(&v, Some("read_file")), &mut GuideLedger::default()),
            Emitted::Declined
        ));
    }

    #[test]
    fn the_same_drift_shows_once_per_ledger() {
        let v = json!({});
        let d = drift(3, vec![changed("src/a.rs#f")]);
        let mut ledger = GuideLedger::default();
        stale_text(emit_stale_anchors(&stale_ctx(&v, &d), &mut ledger));
        assert!(ledger.contains("stale-anchors:docs/superpowers/specs/s.md|src/a.rs#f"));
        assert!(matches!(
            emit_stale_anchors(&stale_ctx(&v, &d), &mut ledger),
            Emitted::Declined
        ));
    }

    #[test]
    fn a_new_drift_of_the_same_document_shows_again() {
        let v = json!({});
        let first = drift(3, vec![changed("src/a.rs#f")]);
        let second = drift(3, vec![changed("src/a.rs#g"), changed("src/a.rs#f")]);
        let mut ledger = GuideLedger::default();
        stale_text(emit_stale_anchors(&stale_ctx(&v, &first), &mut ledger));
        stale_text(emit_stale_anchors(&stale_ctx(&v, &second), &mut ledger));
        assert!(
            ledger.contains("stale-anchors:docs/superpowers/specs/s.md|src/a.rs#f,src/a.rs#g"),
            "the key sorts the targets"
        );
    }

    #[test]
    fn twelve_long_targets_fit_in_one_block_of_at_most_400_bytes() {
        let v = json!({});
        let reasons = (1..=12)
            .map(|i| {
                changed(&format!(
                    "src/librarian/lifecycle/anchor/some_long_module_name.rs#Type/method_{i}"
                ))
            })
            .collect();
        let d = drift(12, reasons);
        let text = stale_text(emit_stale_anchors(
            &stale_ctx(&v, &d),
            &mut GuideLedger::default(),
        ));
        assert!(
            text.len() <= STALE_BLOCK_MAX,
            "{} bytes: {text}",
            text.len()
        );
        assert!(
            text.contains("12 of 12 anchors changed since written"),
            "{text}"
        );
        assert!(text.contains(" more"), "{text}");
        assert!(
            text.contains("method_1 changed"),
            "the first target is listed: {text}"
        );
    }

    #[test]
    fn the_same_targets_in_another_state_show_again() {
        let v = json!({});
        let first = drift(3, vec![changed("src/a.rs#f")]);
        let mut again = drift(3, vec![changed("src/a.rs#f")]);
        again.state = "f re-anchored, then changed again".to_string();
        let mut ledger = GuideLedger::default();
        stale_text(emit_stale_anchors(&stale_ctx(&v, &first), &mut ledger));
        stale_text(emit_stale_anchors(&stale_ctx(&v, &again), &mut ledger));
    }

    /// A real document name appears once in the block, so the targets keep their room.
    #[test]
    fn a_real_spec_name_and_a_long_gone_target_still_name_the_target_within_400_bytes() {
        let v = json!({});
        let mut d = drift(
            1,
            vec![gone(
                "src/librarian/lifecycle/anchor/drift.rs#doc_drift",
                "cannot anchor a symbol in `data.xyz`: no symbol grammar for this file type \
                 (anchor the whole file with `data.xyz`)",
            )],
        );
        d.doc = "docs/superpowers/specs/2026-11-29-anchored-specs-design.md".to_string();
        let text = stale_text(emit_stale_anchors(
            &stale_ctx(&v, &d),
            &mut GuideLedger::default(),
        ));
        assert!(
            text.len() <= STALE_BLOCK_MAX,
            "{} bytes: {text}",
            text.len()
        );
        assert!(
            text.contains("src/librarian/lifecycle/anchor/drift.rs#doc_drift gone"),
            "the target is named: {text}"
        );
        assert!(text.contains("--anchor <targets>"), "{text}");
    }

    #[test]
    fn a_very_long_document_name_keeps_the_block_within_400_bytes() {
        let v = json!({});
        let mut d = drift(1, vec![changed("src/a.rs#f")]);
        d.doc = format!("docs/superpowers/plans/2026-11-27-{}.md", "x".repeat(80));
        let text = stale_text(emit_stale_anchors(
            &stale_ctx(&v, &d),
            &mut GuideLedger::default(),
        ));
        assert!(
            text.len() <= STALE_BLOCK_MAX,
            "{} bytes: {text}",
            text.len()
        );
    }

    /// The spec says a block is under 400 bytes, so 400 itself is too long.
    #[test]
    fn no_block_reaches_400_bytes_whatever_the_target_length() {
        let v = json!({});
        for len in 10..=360 {
            let target = format!("src/{}.rs#f", "x".repeat(len));
            for d in [
                drift(1, vec![changed(&target)]),
                drift(
                    3,
                    vec![gone(&target, "no such symbol"), changed("src/b.rs#g")],
                ),
            ] {
                let text = stale_text(emit_stale_anchors(
                    &stale_ctx(&v, &d),
                    &mut GuideLedger::default(),
                ));
                assert!(
                    text.len() < STALE_BLOCK_MAX,
                    "{} bytes at target length {len}: {text}",
                    text.len()
                );
            }
        }
    }

    /// A target or a reason is document text. `-->` in it would close the comment early and a
    /// line break would split the block, so each is written out of the block.
    #[test]
    fn a_comment_close_or_a_line_break_in_a_target_or_a_why_cannot_end_the_block_early() {
        let v = json!({});
        let d = drift(
            3,
            vec![
                changed("docs/a.md#Why --> because"),
                gone("src/a.rs#g", "was here --> now\ngone\r\nfor good"),
            ],
        );
        let text = stale_text(emit_stale_anchors(
            &stale_ctx(&v, &d),
            &mut GuideLedger::default(),
        ));
        assert_eq!(
            text.matches("-->").count(),
            1,
            "only the closing mark: {text}"
        );
        assert!(text.trim_end().ends_with("-->"), "{text}");
        assert!(!text[1..].contains('\n'), "one line: {text:?}");
        assert!(!text.contains('\r'), "{text:?}");
        assert!(text.contains("Why"), "the target is still named: {text}");
    }

    #[test]
    fn a_long_why_is_cut_on_a_character_boundary() {
        let v = json!({});
        let d = drift(1, vec![gone("src/a.rs#g", &"é".repeat(200))]);
        let text = stale_text(emit_stale_anchors(
            &stale_ctx(&v, &d),
            &mut GuideLedger::default(),
        ));
        assert!(
            text.len() <= STALE_BLOCK_MAX,
            "{} bytes: {text}",
            text.len()
        );
        assert!(text.contains("src/a.rs#g gone (é"), "{text}");
    }

    #[test]
    fn the_stale_block_starts_on_its_own_line() {
        let v = json!({"status": "ok"});
        let d = drift(1, vec![changed("src/a.rs#f")]);
        let Emitted::Claimed(e) =
            emit_stale_anchors(&stale_ctx(&v, &d), &mut GuideLedger::default())
        else {
            panic!("a drift must claim");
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
