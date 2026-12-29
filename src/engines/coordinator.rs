//! The fan-out that decides what a tool response carries, Layer 2 of
//! `docs/superpowers/specs/2026-09-02-retrieval-engine-coordination-design.md`.
//!
//! Post phase only. This module owns **ordering**, **corpus exclusivity** and
//! the **idle re-arm tick**; it owns no knowledge of guides, rules, or the
//! `Tool` trait. Each engine's body lives in [`super::emitters`].

use super::{Corpus, EngineDecl, RetrievalKey, ENGINES};
use crate::tools::guide_emit::GuideDeliveryShape;
use crate::tools::guide_ledger::GuideLedger;
use crate::usage::deliveries::{BlockDigest, DeliveryRecord};
use rmcp::model::Content;
use serde_json::Value;

/// Everything a post-phase engine may read about the call.
///
/// `content_topic` is resolved by the caller rather than by asking the tool,
/// for two reasons: the coordinator must not depend on the `Tool` trait, and
/// a default trait method cannot coerce `&self` to `&dyn Tool` anyway.
pub(crate) struct PostCtx<'a> {
    pub selector: Option<&'a str>,
    pub value: &'a Value,
    /// `Tool::relevant_guide_topic(value)`.
    pub content_topic: Option<&'a str>,
    /// Whether the progressive-disclosure gate fires:
    /// `exceeds_inline_limit(&json) || output_id is a STRING`, where a `@bg_*`
    /// string does not count (it names a job that was started, not output that
    /// did not fit), exactly as computed where `call_content` builds this
    /// struct — the `overflowing:` field of its `PostCtx { … }` literal.
    /// Precomputed because deciding it requires the serialised JSON, which the coordinator does not hold.
    ///
    /// Read `is a string` literally: the gate is `.and_then(|v| v.as_str())`,
    /// so a present-but-non-string `output_id` does **not** fire it. No
    /// producer emits a non-string today, so no test would catch a gate that
    /// drops the string check and keeps the `@bg_*` exclusion.
    ///
    /// **Not** the same condition as the separate buffering decision —
    /// `call_content`'s `let primary = if exceeds_inline_limit(&json) &&
    /// !self.force_inline()`, a few lines below the construction. That one
    /// carries a `force_inline` term, this gate does not. A `force_inline`
    /// tool whose JSON exceeds the inline limit is never buffered, but this
    /// field must still be `true` for it, because the disjunction above never
    /// consults `force_inline` either. Latent today (the only `force_inline`
    /// tool, `get_guide`, declares no `relevant_guide_topic`, so
    /// `emit_guide_sections` never reaches the check this field feeds) —
    /// computing `overflowing` from the buffering decision instead is a
    /// silent byte diff with no dedicated detector.
    ///
    /// Both references above name a **construct** — a field in a named
    /// struct literal, a binding in a named function — rather than a line.
    /// This doc carried three `types.rs:<line>` citations until Plan 3, and
    /// the commit that wired the coordinator invalidated all three, one of
    /// them (`:1162`) pointing past a file that is now 1112 lines long.
    ///
    /// **Quoting the expression text is not the fix, and the same refactor
    /// proved it.** Ten sites across five files cite the opener's old trigger
    /// as `!emitted.contains(SESSION_OPENING_GUIDE)` — verbatim, in
    /// backticks, no line numbers — and every one rotted, because Plan 3
    /// rewrote the expression itself to `ledger.contains(topic)` and moved it
    /// to `emitters::emit_session_opener`. A quoted expression is a claim
    /// about a revision exactly as a line number is; it merely fails later
    /// and less visibly, since a stale quote still reads as precise.
    ///
    /// What survives a move is the **named item** (`emit_session_opener`) or
    /// the **property** ("the opener fires when its topic is absent from the
    /// ledger"). Prefer those; the `let primary = …` quote below is kept only
    /// because the two gates must be distinguished *as written*, and it is
    /// the weakest reference on this page.
    pub overflowing: bool,
    /// The call's `path`, relative to the project root with forward slashes, when it names a
    /// file the path lookups could match; `None` otherwise. This and the three fields below are
    /// read only by the path engines, which run through `path_delivery::deliver_path` with
    /// them filled from `path_delivery::PathFacts`; `run_post` callers leave them empty.
    pub anchored_path: Option<&'a str>,
    /// The live box entries and the live specs and plans anchored at `anchored_path`, box entries
    /// first in `(box_key, key)` order, then documents by path, looked up by
    /// `path_delivery::path_facts` before any ledger lock. Empty when there is no path.
    pub anchored: &'a [crate::librarian::lifecycle::anchored::AnchoredEntry],
    /// The anchors of the spec or plan named by `anchored_path` that changed or are gone, judged
    /// by `path_delivery::path_facts` before any ledger lock. `None` when the call names no live
    /// document, or the document has no drift.
    pub doc_drift: Option<&'a crate::librarian::lifecycle::anchor::drift::DocDrift>,
    /// The spec or plan this call wrote, when it is live and has no anchors, judged by
    /// `path_delivery::path_facts` before any ledger lock. `None` for a read, a failed or held
    /// write, and any other path.
    pub doc_unanchored: Option<&'a str>,
}

/// One engine's contribution to one response.
#[derive(Default)]
pub(crate) struct Emission {
    /// Drives the single legacy `_guide_hint` field on the primary block.
    /// There is exactly one such field, so at most one hint survives a
    /// response — see `run_post_in`.
    pub hint: Option<(String, GuideDeliveryShape)>,
    pub blocks: Vec<Content>,
    /// Record-only: which engine contributed what, for `usage.db`'s
    /// `deliveries_json` (`crate::usage::deliveries`). Filled by `run_post_in`
    /// on the aggregate it returns, and by nothing else. An emitter's own
    /// `Emission` leaves it empty, and `run_post_in` never reads it there.
    pub deliveries: Vec<DeliveryRecord>,
}

impl Emission {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by emitters::tests to assert on an Emission's emptiness now \
                    that Plan 2 wired the emitters; run_post_in itself never calls it \
                    — it checks claimed-and-empty through Emitted::Claimed's own match \
                    arm, not this method — so it stays a test-only helper until some \
                    future caller reads it in production"
        )
    )]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}

/// Whether an engine's trigger fired — which is **not** the same question as
/// whether it produced bytes.
///
/// The distinction is load-bearing and pre-dates this module. The session
/// opener's pre-refactor branch returned `(None, Vec::new())` when its topic
/// failed to build, rather than falling through to guide-sections: a fired
/// trigger that ships nothing still spends the call. Collapsing these two into
/// `Vec<Content>` would silently restore the fall-through.
pub(crate) enum Emitted {
    /// Trigger did not fire. Later engines in the same corpus may still run.
    Declined,
    /// Trigger fired. No later engine in the same corpus runs, even if this
    /// emission is empty.
    Claimed(Emission),
}

/// `run_post`'s logic, generic over the engine list.
///
/// Split out so the ordering rules can be exercised against synthetic engines
/// — the live registry cannot produce a claimed-but-empty first engine, and
/// that is exactly the case worth pinning. Same idiom, same reason, as
/// `operator_rules::route::route_in`.
pub(crate) fn run_post_in<'e>(
    engines: impl IntoIterator<Item = &'e EngineDecl>,
    ctx: &PostCtx<'_>,
    ledger: &mut GuideLedger,
) -> Emission {
    // Anonymous-tier idle re-arm, coordinator-level and FIRST. The session
    // opener's trigger reads the ledger this may re-arm, so running the tick
    // inside any one engine would order it against that engine alone.
    let rearmed = ledger.tick();
    if rearmed > 0 {
        tracing::debug!("anonymous guide ledger idle TTL re-armed {rearmed} topic(s)");
    }

    let mut out = Emission::default();
    let mut claimed: Vec<Corpus> = Vec::new();
    for engine in engines {
        let Some(emit) = engine.emit_post else {
            continue;
        };
        if claimed.contains(&engine.corpus) {
            continue;
        }
        // Record-only, for `Emission::deliveries`: snapshot the ledger so the keys
        // THIS engine adds can be told apart from keys already stamped.
        let before = ledger.key_set();
        let Emitted::Claimed(e) = emit(ctx, ledger) else {
            continue;
        };
        claimed.push(engine.corpus);
        let mut kept_hint = false;
        if out.hint.is_none() {
            kept_hint = e.hint.is_some();
            out.hint = e.hint;
        }
        let ledger_keys: Vec<String> = ledger.key_set().difference(&before).cloned().collect();
        let blocks: Vec<BlockDigest> = e.blocks.iter().map(BlockDigest::of).collect();
        // A claim that contributed nothing is not a delivery. `operator-rules`
        // claims on every call with a selector, so recording empty claims would
        // leave `[]` unwritable. See `DeliveryRecord`.
        if !blocks.is_empty() || !ledger_keys.is_empty() || kept_hint {
            // The causes ride the first delivery recorded, so a cause is never
            // taken by a response that delivered nothing.
            let rearm = if out.deliveries.is_empty() {
                ledger.take_rearm_causes()
            } else {
                Vec::new()
            };
            out.deliveries.push(DeliveryRecord {
                engine: engine.id,
                ledger_keys,
                blocks,
                hint: kept_hint,
                rearm,
            });
        }
        out.blocks.extend(e.blocks);
    }
    out
}

/// The live fan-out, bound to the engines of [`ENGINES`] that are not keyed on
/// [`RetrievalKey::Path`]. The path engines run through
/// [`super::path_delivery::deliver_path`], on the principal's anchored ledger.
pub(crate) fn run_post(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emission {
    run_post_in(
        ENGINES.iter().filter(|e| e.key != RetrievalKey::Path),
        ctx,
        ledger,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::{Mode, RetrievalKey};
    use crate::tools::guide_ledger::GuideLedger;
    use rmcp::model::Content;
    use serde_json::json;

    fn owns_nothing(_k: &str) -> bool {
        false
    }

    fn decl(
        id: &'static str,
        corpus: Corpus,
        emit: fn(&PostCtx<'_>, &mut GuideLedger) -> Emitted,
    ) -> EngineDecl {
        EngineDecl {
            id,
            key: RetrievalKey::CallShape,
            corpus,
            mode: Mode::Push,
            owns_key: owns_nothing,
            emit_post: Some(emit),
        }
    }

    fn claims_a_block(_c: &PostCtx<'_>, _l: &mut GuideLedger) -> Emitted {
        Emitted::Claimed(Emission {
            hint: Some(("first".into(), GuideDeliveryShape::Whole)),
            blocks: vec![Content::text("FIRST")],
            ..Default::default()
        })
    }
    fn claims_nothing(_c: &PostCtx<'_>, _l: &mut GuideLedger) -> Emitted {
        Emitted::Claimed(Emission::default())
    }
    fn declines(_c: &PostCtx<'_>, _l: &mut GuideLedger) -> Emitted {
        Emitted::Declined
    }
    fn claims_second(_c: &PostCtx<'_>, _l: &mut GuideLedger) -> Emitted {
        Emitted::Claimed(Emission {
            hint: Some(("second".into(), GuideDeliveryShape::Whole)),
            blocks: vec![Content::text("SECOND")],
            ..Default::default()
        })
    }

    fn inserts_k1_and_claims_abc(_c: &PostCtx<'_>, l: &mut GuideLedger) -> Emitted {
        l.insert("k1".to_string());
        Emitted::Claimed(Emission {
            hint: None,
            blocks: vec![Content::text("abc")],
            ..Default::default()
        })
    }

    /// SHA-256("abc"), the FIPS 180-2 example vector. A literal rather than a
    /// digest recomputed in the test, so a wrong digest cannot agree with itself.
    const SHA256_OF_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn reports_ledger_state(_c: &PostCtx<'_>, l: &mut GuideLedger) -> Emitted {
        Emitted::Claimed(Emission {
            hint: None,
            blocks: vec![Content::text(if l.contains("stale") {
                "STILL-THERE"
            } else {
                "REARMED"
            })],
            ..Default::default()
        })
    }

    fn ctx<'a>(v: &'a serde_json::Value) -> PostCtx<'a> {
        PostCtx {
            selector: Some("t.a"),
            value: v,
            content_topic: None,
            overflowing: false,
            anchored_path: None,
            anchored: &[],
            doc_drift: None,
            doc_unanchored: None,
        }
    }

    fn texts(e: &Emission) -> Vec<String> {
        e.blocks
            .iter()
            .filter_map(|b| b.as_text().map(|t| t.text.clone()))
            .collect()
    }

    /// The load-bearing one. A CLAIMED-but-empty engine still spends its
    /// corpus: the pre-refactor `if/else` returned `(None, Vec::new())` when
    /// the opener's `guide_block` came back `None`, rather than falling
    /// through to guide-sections. Mutating `Emitted::Claimed(e) if
    /// e.is_empty() => continue` reds this test and only this test.
    #[test]
    fn a_claim_spends_its_corpus_even_when_it_emits_nothing() {
        let v = json!({});
        let engines = [
            decl("empty-claimer", Corpus::CompiledGuides, claims_nothing),
            decl("would-emit", Corpus::CompiledGuides, claims_a_block),
        ];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert!(texts(&out).is_empty(), "got {:?}", texts(&out));
        assert!(out.hint.is_none());
    }

    #[test]
    fn a_decline_passes_the_corpus_to_the_next_engine() {
        let v = json!({});
        let engines = [
            decl("decliner", Corpus::CompiledGuides, declines),
            decl("would-emit", Corpus::CompiledGuides, claims_a_block),
        ];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert_eq!(texts(&out), vec!["FIRST".to_string()]);
    }

    #[test]
    fn engines_in_different_corpora_both_emit_in_registry_order() {
        let v = json!({});
        let engines = [
            decl("guides", Corpus::CompiledGuides, claims_a_block),
            decl("rules", Corpus::OperatorLedger, claims_second),
        ];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert_eq!(texts(&out), vec!["FIRST".to_string(), "SECOND".to_string()]);
    }

    /// The primary block carries exactly one `_guide_hint` field, so a second
    /// hint has nowhere to go. The rule is FIRST NON-`None` HINT WINS, not
    /// strictly "first claimant": a claim whose `Emission::hint` is `None`
    /// (an operator-rules claim carrying no guide hint, for instance) does
    /// NOT suppress a later engine's hint — `run_post_in` only skips the
    /// assignment once `out.hint` already holds `Some`. Both of this test's
    /// emitters carry a hint, so it cannot distinguish "first claimant wins"
    /// from "first non-`None` hint wins"; see `run_post_in` for the actual
    /// rule and its rationale.
    #[test]
    fn only_the_first_hint_survives() {
        let v = json!({});
        let engines = [
            decl("guides", Corpus::CompiledGuides, claims_a_block),
            decl("rules", Corpus::OperatorLedger, claims_second),
        ];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert_eq!(out.hint.map(|(t, _)| t), Some("first".to_string()));
    }

    /// FIRST NON-`None` HINT WINS, not "first claimant wins" — the two are
    /// indistinguishable when every claimant carries a hint, which is why
    /// `only_the_first_hint_survives` above cannot pin the actual rule. Here
    /// the first claimant (`claims_nothing`, a different corpus so it does
    /// not block the second engine from running) carries no hint at all, so
    /// only the SECOND engine's hint can produce a `Some` below.
    ///
    /// The isolating mutation is at the assignment gate itself
    /// (`coordinator.rs`'s `run_post_in`): changing `if out.hint.is_none()`
    /// to `if claimed.len() == 1` — NOT breaking the loop, just changing
    /// which claim's hint is allowed to land. Both conditions agree on every
    /// *other* test in this module (each has at most one claim whose hint
    /// matters, so "first claim" and "hint not yet set" coincide), which is
    /// exactly why this mutation is isolating: verified by hand-mutating
    /// `run_post_in` to that gate and re-running this module's tests —
    /// `a_hintless_claim_does_not_block_a_later_hint` reds (`out.hint` comes
    /// back `None` instead of `Some("first")`) while `only_the_first_hint_survives`
    /// and `engines_in_different_corpora_both_emit_in_registry_order` both
    /// still pass. (An earlier report of this mutation described inserting a
    /// loop-`break` on `claimed.len() == 1` instead — that is a different,
    /// blunter mutation that also reds `engines_in_different_corpora_both_emit_in_registry_order`,
    /// so it proved nothing about this test's unique contribution.)
    #[test]
    fn a_hintless_claim_does_not_block_a_later_hint() {
        let v = json!({});
        let engines = [
            decl("rules", Corpus::OperatorLedger, claims_nothing),
            decl("guides", Corpus::CompiledGuides, claims_a_block),
        ];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert_eq!(out.hint.map(|(t, _)| t), Some("first".to_string()));
    }

    /// An engine with no emitter is skipped, not treated as a decline that
    /// claims nothing — `craft-skills` is `Mode::Unmanaged` and must not be
    /// able to spend a corpus it does not draw from.
    #[test]
    fn an_engine_without_an_emitter_is_skipped() {
        let v = json!({});
        let mut unwired = decl("unwired", Corpus::CompiledGuides, claims_a_block);
        unwired.emit_post = None;
        let engines = [unwired, decl("real", Corpus::CompiledGuides, claims_second)];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert_eq!(texts(&out), vec!["SECOND".to_string()]);
    }

    /// The idle re-arm tick is coordinator-level and FIRST, not merely
    /// present somewhere in `run_post_in` — the session opener's trigger
    /// reads the ledger this tick may re-arm (see `run_post_in`'s doc
    /// comment), so running it after even one engine reorders it against
    /// that engine's own read. A topic backdated past the TTL must already
    /// be gone by the time the first engine's emitter observes the ledger.
    #[test]
    fn the_idle_tick_runs_before_any_engine_observes_the_ledger() {
        let v = json!({});
        let mut ledger = GuideLedger::anonymous(Some(std::time::Duration::from_secs(60)));
        ledger.insert("stale".to_string());
        ledger.backdate_for_test("stale", chrono::Duration::seconds(120));
        let engines = [decl(
            "reporter",
            Corpus::CompiledGuides,
            reports_ledger_state,
        )];
        let out = run_post_in(&engines, &ctx(&v), &mut ledger);
        assert_eq!(texts(&out), vec!["REARMED".to_string()]);
    }

    fn engines_recorded(e: &Emission) -> Vec<&'static str> {
        e.deliveries.iter().map(|d| d.engine).collect()
    }

    #[test]
    fn each_claiming_engine_is_recorded_with_the_keys_it_added_and_its_block_digests() {
        let v = json!({});
        let mut ledger = GuideLedger::default();
        // Load-bearing: a key stamped BEFORE the engine ran must not be attributed
        // to it. Without it, recording the whole key set instead of the difference
        // yields the same `["k1"]` and survives.
        ledger.insert("pre-existing".to_string());
        let engines = [decl(
            "keyed",
            Corpus::CompiledGuides,
            inserts_k1_and_claims_abc,
        )];
        let out = run_post_in(&engines, &ctx(&v), &mut ledger);
        assert_eq!(out.deliveries.len(), 1, "got {:?}", out.deliveries);
        let r = &out.deliveries[0];
        assert_eq!(r.engine, "keyed");
        assert_eq!(r.ledger_keys, vec!["k1".to_string()]);
        assert_eq!(
            r.blocks,
            vec![crate::usage::deliveries::BlockDigest {
                sha256: SHA256_OF_ABC.to_string(),
                bytes: 3,
            }]
        );
        assert!(!r.hint, "this engine carried no hint");
    }
    /// A cause rides the FIRST delivery recorded and no other: attaching it to every
    /// delivery of the response would count one re-arm once per engine, and taking
    /// it on a response that delivered nothing would lose it before any repeat.
    #[test]
    fn a_rearm_cause_rides_the_first_delivery_only_and_survives_an_empty_response() {
        use crate::tools::guide_ledger::RearmCause;
        let v = json!({});
        let mut ledger = GuideLedger::default();
        ledger.insert("held".to_string());
        ledger.clear(RearmCause::PostCompact);

        let nothing = [decl("empty", Corpus::CompiledGuides, claims_nothing)];
        let out = run_post_in(&nothing, &ctx(&v), &mut ledger);
        assert!(out.deliveries.is_empty());

        let two = [
            decl("guides", Corpus::CompiledGuides, claims_a_block),
            decl("rules", Corpus::OperatorLedger, claims_second),
        ];
        let out = run_post_in(&two, &ctx(&v), &mut ledger);
        assert_eq!(out.deliveries.len(), 2);
        assert_eq!(out.deliveries[0].rearm, vec!["post_compact"]);
        assert!(out.deliveries[1].rearm.is_empty());

        let out = run_post_in(&two, &ctx(&v), &mut ledger);
        assert!(
            out.deliveries.iter().all(|d| d.rearm.is_empty()),
            "taken once"
        );
    }

    /// The decliner's absence is only evidence beside the claimer's presence: an
    /// empty `deliveries` would satisfy the first assertion alone.
    #[test]
    fn a_declining_engine_leaves_no_record() {
        let v = json!({});
        let engines = [
            decl("decliner", Corpus::CompiledGuides, declines),
            decl("would-emit", Corpus::CompiledGuides, claims_a_block),
        ];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert_eq!(engines_recorded(&out), vec!["would-emit"]);
    }

    /// A claim that shipped nothing is not a delivery. `operator-rules` claims on
    /// every call with a selector, which is every call, so recording empty claims
    /// would put an entry in every row and `[]` could never be written.
    #[test]
    fn a_claim_that_delivers_nothing_leaves_no_record() {
        let v = json!({});
        let engines = [
            decl("empty-claimer", Corpus::OperatorLedger, claims_nothing),
            decl("guides", Corpus::CompiledGuides, claims_a_block),
        ];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert_eq!(engines_recorded(&out), vec!["guides"]);
    }

    /// Both engines carry a hint and both are recorded, so the flag, not the
    /// record's presence, is what tells them apart.
    #[test]
    fn hint_is_marked_only_on_the_engine_whose_hint_survived() {
        let v = json!({});
        let engines = [
            decl("guides", Corpus::CompiledGuides, claims_a_block),
            decl("rules", Corpus::OperatorLedger, claims_second),
        ];
        let out = run_post_in(&engines, &ctx(&v), &mut GuideLedger::default());
        assert_eq!(out.hint.map(|(t, _)| t), Some("first".to_string()));
        let flags: Vec<(&str, bool)> = out.deliveries.iter().map(|d| (d.engine, d.hint)).collect();
        assert_eq!(flags, vec![("guides", true), ("rules", false)]);
    }
}
