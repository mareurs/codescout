---
kind: entry
status: accepted
title: 'One measure of the delivered response: outside core, an inline gate measures the response as it is delivered'
anchors:
- src/tools/core/response_fit.rs sha256:0c8992c458ed75b3fb06796913bb63db842a504b0eb80cd3fdc3553d720b9166
- src/tools/core/types.rs#delivered_len sha256:d495210b71c444312e853bdb50fc845fe927988b710dcffe7e8b6d3b9877c714
- tests/inline_gates.rs#every_length_gate_outside_core_names_its_unit sha256:b39b2ddab52b670b680ba1df10d4439cff208352bf1fbac563ced2fc0633d661
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-25 accepted confirmed codescout:e92f6828-30de-424b-8042-683a37e13e68'
source: migrated from docs/adrs/2026-10-07-one-measure-of-the-delivered-response.md on 2026-11-23
status_since: 2026-11-25
---

**Decision:** One module, `src/tools/core/response_fit.rs`, owns "the response as delivered": code outside `core` decides inline or buffered only with `response_fits` (the serialized, as-delivered response is within the limit), `response_room` (the limit less the delivered length of the widest skeleton) or `body_alone_overflows` (a one-direction shortcut: a raw body alone over the limit proves the response is over); the text predicate `exceeds_inline_limit` is private to `core` in production, so a raw-body gate outside `core` does not compile, and each production use of the length form `exceeds_inline_limit_len` outside `core` carries a `// inline-gate:` annotation naming its unit.

**Scope:** The inline-or-buffered decisions of the tools (Phase A of the 2026-10-07 record). Not covered: keys added after a gate decided (root 2: the tool's own job, closed site by site; see Phase C below); a deliberate bypass such as `response_fits(&json!(content))`, which measures the body alone and which types cannot stop; a length-form value used as a pointer, which the annotation rule does not see; `run_command`'s compaction filter, which compares the raw stream lengths to the limit directly (`src/tools/run_command/output.rs:1769`); `legibility`'s `over_budget_bodies`, which flags a symbol body on its raw length; and the `file_id` backstop (Phase B), which is not decided.

**Context:** Decided 2026-10-07, after the byte-bound sibling sweep (`docs/issues/archive/2026-10-06-sibling-sweep-the-byte-bound-defect-recurred-across-tools.md`), which found one defect in nine tools and arms over six review rounds: a size measured in one unit or on part of the response, and a different thing returned. On 2026-10-07 31 production call sites outside `core` decided inline or buffered, in three shapes; the room formula existed twice; and a third measure, `delivered_len`, was the only one that knew the cut record is stripped before delivery. The defect had two roots: the unit (a raw body returned escaped inside a larger object) and late keys (a key added after the gate decided). The record laid out three phases: A (the module and the visibility wall), B (extend the one-handle backstop to `file_id` envelopes; open: clipping a page's `content` makes `shown_lines` and `next` claim lines the caller did not see) and C (one carrier for late keys). Phase C was decided against on 2026-10-07 after a survey: the three carriers (`LateKeys`, `extra`, `noted`) share no interface and are built at different times, and unifying them would have fixed none of the three dangerous sites the survey found. The rule that replaced C: every arm that can be returned passes `response_fits` or has a statically bounded shape, and a test per arm says which.

**Alternatives considered:**
- Keep reviewing. Lost: six rounds each found new siblings; a review proves the arms it probed, not the next one added.
- A lint alone, with no change of visibility. Lost as the first move: a text scan cannot tell a serialized argument from a raw one and needs an annotation escape for every legitimate use; visibility is a compile error with no false positives. The lint is kept for the `_len` form only.
- One `inline_or(candidate, fallback)` combinator. Lost: each fallback differs (`file_id`, pagination, summary), so it saves nothing and hides the branch.
- Phase B first. Lost as the first move: it closes the second-handle contract for `file_id` tools but leaves every unit error as a silent clip.
- A typed `Draft` returned by every tool, with the gate moved into `call_content`. Lost for now: it changes the `Tool` trait for about 30 tools to solve root 2.

**Consequences:** Now easier: a new tool cannot write a raw-body gate; the response-size formula exists once, so the cut-record rule cannot drift between sites; a reviewer has one name to search for. Now harder: `response_fits` takes a `Value`, so a gate builds its candidate first (`body_alone_overflows` keeps that cost off huge bodies); a late key is still found only by a probe through the real tool; the source check cuts production from test code by test-gated item, so it depends on its lexer keeping its place in every tracked file.

**Change scenarios absorbed:** A new tool or arm adds its own inline gate: it must use `response_fits` or `response_room`. The cut-record key changes, or another key is stripped before delivery: one function changes. The limit changes (`MAX_INLINE_TOKENS`): one constant.

**Revisit-when:** Another late-key bug appears in a shape the survey did not cover (re-survey; a unified carrier needs a shared interface first). A `file_id` tool ships a second handle (then build Phase B; since 2026-10-08 that means a real-file, `read_markdown` or `memory` arm, because a read of a buffer ref carries no `file_id`). The `Tool` trait is reworked for another reason (then reconsider `Draft`).

**Evidence:** As of 2026-11-23:
- `src/tools/core/response_fit.rs:25-27` (`response_fits`: `!exceeds_inline_limit_len(delivered_len(value))`), `:38-40` (`response_room`: `INLINE_MAX_RESPONSE_LEN.saturating_sub(delivered_len(widest))`), `:49-51` (`body_alone_overflows`).
- `src/tools/core/types.rs:161-168` (`delivered_len`): the serialized length without the cut record.
- `src/tools/core/types.rs:56-59`: `exceeds_inline_limit` is `pub(super)` under `cfg(not(test))`, so it is callable only inside `core` in production; `:72-74`: `exceeds_inline_limit_len` stays `pub(crate)`.
- The two production `_len` sites outside `core` are both in `src/tools/command_summary.rs`, each annotated: `:918-920` and `:931-933`. `run_command/output.rs` keeps its room through `response_room` (`inline_stdout_room`, `:1150-1151`), and `read_file.rs` sizes its pages with `response_room` (`:623`, `:636`).
- `tests/inline_gates.rs:666-681` (`every_length_gate_outside_core_names_its_unit`): reds on an unannotated `_len` call outside `core`, with a non-vacuity check that at least one such call was found; `:650-663` checks that the scanner keeps its place through every tracked file.

**Confidence basis:** High on Phase A's boundary and the visibility wall: a production call of the text predicate outside `core` failed to compile and a deleted annotation failed the source check, both shown by mutation when it landed. Medium on the annotation check. Phase B is not decided.

## Amendments

**2026-10-07: Phase C decided against; the late-key survey and its rule.** A survey of 22 sites in the tools that return their own handle (`read_file`, its markdown arms, `memory`, `run_command`) and in `call_content` found 9 counted by the gate, 13 uncounted and harmless (they overshoot the limit without minting a handle), and 3 uncounted and dangerous: `memory`'s `missing` list in the `file_id` fallback arm, `run_command`'s pending-ack and timeout shapes with an unbounded `jobs` list, and `memory`'s `extra` keys re-applied to the fallback arm. All three were fixed the same day (the `memory` fallback is built with every key and measured; `jobs` is bounded at 8 jobs and 300 escaped bytes a command). The rule that replaces a unified carrier: every arm that can be returned either passes `response_fits` or has a statically bounded shape.

## Reaffirmed

2026-11-23: The anchored code changed only in a comment or a message that cited a moved `docs/adrs/` path; commit 595199368 repointed that citation to the adr box. The decision, and the code it rests on, are unchanged; the anchors are re-hashed.

2026-11-25: The anchored code changed only in a comment or message that cites this decision: the citation moved from docs/trackers/ledgers/adr/ to docs/boxes/knowledge/adr/ in the box migration (a15dcd567). The decision holds.
