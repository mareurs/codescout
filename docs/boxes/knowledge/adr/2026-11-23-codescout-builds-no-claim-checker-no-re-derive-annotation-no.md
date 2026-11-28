---
kind: entry
status: accepted
title: 'codescout builds no claim-checker: no re-derive annotation, no runner, no lint over dated claims'
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
source: migrated from docs/adrs/2026-09-14-state-the-property-not-the-snapshot.md on 2026-11-23
status_since: 2026-11-23
---

**Decision:** codescout does not build a claim-checking mechanism: no opt-in `re-derive: <command>` annotation on dated claims, no runner that re-derives them, and no lint over dated values in prose or comments.

**Scope:** Mechanised checking of durable claims (a dated count or measurement in a comment, a doc or a ledger). Not covered: the authoring rule that a durable claim states a property, or ships its derivation where only a measurement will do; that is a working law of the conventions (`docs/conventions/observer-blindness-long-form.md`), not a decision of this box. Not evaluated, so not ruled out: a mandatory annotation tied to a trigger that fires anyway.

**Context:** Decided 2026-09-14. A doc comment at `tests/issue_clusters.rs` justified a test's existence with a corpus snapshot ("zero bug files carry a `cluster/` tag in flow style") stamped "Verified by mutation, not assumed". It was exact when written (`3be0088e`, 2026-09-01); the first flow-style tag landed 38 hours later (`07b7819c`), and the conclusion inverted. The comment was then copied into a session log and used as an argument (`docs/trackers/claim-decay.md` [[2026-11-25-dc-6-a-test-s-doc-comment-recorded-a-corpus-snapshot-as-the:DC-6]]). The stamp, not the staleness, was the mechanism: a bare claim invites a check, a stamped one forecloses it. The question was whether a mechanism should catch this class.

**Alternatives considered:**
- An opt-in `re-derive: <command>` annotation with a runner. Lost on a structural ground: an author opts in at write time, when the claim is true and the author already sees it as decayable, so the annotated set is biased away from the claims that decay; the two populations are disjoint at any uptake. Corroborated that day: the existing prose mandate to ship a derivation had 0 uptake across 77 dated "measured" claims in 43 Rust files at `9045c56a`.
- A test that pins the corpus premise (flow-style tags at zero). Lost: it would have redded on 2026-09-03, and it forbids a form the project supports on purpose (`cluster_tags` reads both YAML forms, and `the_hook_script_agrees_on_both_yaml_tag_styles` proves it).
- Parity between `Mutation that must kill this:` annotations. Lost: it would not have fired; the contradiction was between free prose and an annotation.
- A lint over bare dated values. Lost: most of the 77 are fixed facts with no cheap re-derivation, and a campaign over a population that is mostly fine is the coverage-ratio trap (`OB-1`).

**Consequences:** Now easier: a session that proposes a claim-checker finds the measurement and the selection argument instead of re-deriving them. Now harder: nothing enforces the class; decay of a dated claim stays caught by readers, and the claim-decay tracker is the evidence base, not a gate.

**Change scenarios absorbed:** A session proposes an annotation-and-runner, or a pin of a corpus population to protect a sentence of prose.

**Revisit-when:** An author is found to have annotated a claim they did not perceive as decayable (the only evidence that bears on the selection argument), or a claim-decay instance ships a user-visible defect rather than misleading an author. Voluntary uptake of an annotation is explicitly not a trigger: the bias is in which claims get annotated, not in how many.

**Unanchored:** a decision not to build; no code implements it.

**Evidence:** As of 2026-11-23, no claim-checker exists: a search for `re-derive:` over `src/`, `tests/`, `scripts/`, `crates/` and `.codescout/scripts/` finds no match. The supported form the premise test would forbid: `tests/issue_clusters.rs:282` (`cluster_tags`, whose doc comment at `:275-281` says not to restate a snapshot count) and `:1157` (`the_hook_script_agrees_on_both_yaml_tag_styles`). The instance: `docs/trackers/claim-decay.md:471` ([[2026-11-25-dc-6-a-test-s-doc-comment-recorded-a-corpus-snapshot-as-the:DC-6]]).

**Confidence basis:** High: the premise test and the parity check were settled against the code and the case, and the rejection of the annotation rests on a property (selection bias), not on the 0-of-77 count, which is a snapshot.
