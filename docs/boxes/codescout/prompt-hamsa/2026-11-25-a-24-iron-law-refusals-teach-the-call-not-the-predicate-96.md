---
kind: entry
status: open
title: 'A-24: Iron-Law refusals teach the call, not the predicate: 96% immediate compliance but 47-71% per-session repeat,'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-24
**Date:** 2026-08-16
**Artifact:** codescout's Iron-Law refusal surface — `detect_il3_violation` / `check_source_file_access` messages (`src/util/path_security.rs`) and the guide-delivery hook in `Tool::call_content`. Corpus: codescout-only `.codescout/usage.db`, 2026-07-17..2026-08-16, 20,323 calls / 894 errors.
**Gap:** Iron-Law violations are 62% of all errors (557/894), and the refusal message is the only surface that reaches an agent at the moment of the mistake. Read as a stranger, it names WHAT was blocked and never WHY the predicate fired: the list of unbounded producers lives in a 13-entry array in path_security.rs that no surface exposes. Two measurements separate the halves. Immediate compliance is 96% (165/171 next-calls succeed) and immediate repeat 3% — replicating [[2026-08-15-tool-usage-investigation:TU-7]]'s finding that this guard is healthy — while PER-SESSION repeat is 47% for il3_pipe and 71% for il1 (24 sessions, worst case 33 refusals over seven hours). So agents obey every time and cannot predict the next one: the message teaches the CALL, not the PREDICATE. The guide that holds the predicate, `iron-laws-detail` (9.9 KB), was fetched ONCE in 30 days against those 557 violations — [[2026-11-25-a-10-channel-is-inert-over-distance-too-a-once-fetched:A-10]]'s 'never fetched' mode — and could not have arrived anyway: guide injection sits after `self.call(..)?` in `call_content`, so an Err never reaches it. Second, independent gap found in the same pass: the gate was ALSO over-firing. 47 of 94 `git` refusals carried an explicit output limiter, and 43 of 111 `shell_on_source` refusals were either `wc` (a count, not content) or a path outside the project, where the suggested `symbols` remedy cannot serve at all.
**Move:** Pre-registered no-ship rule BEFORE running anything: 'if repeat-violation-after-refusal is near zero, the refusal message already suffices and this boundary is a wall in an empty field.' Base arm run against 557 real refusals — returned 38-71% across four families, refuting no-ship, with a clean internal control at 0% (il4/il5, 18 sessions, worst case 1) proving the channel CAN teach when the predicate is total rather than conditional. Then three moves, smallest first: (1) 06a53ad3 + ccf41cc6 — make `git` flag-conditional, mirroring the `grep`/`find` refinements the same function already had, and rewrite the refusal to state the condition rather than a stale binary list; (2) be4a679b + 433100bd — stop refusing `wc` and out-of-project paths; (3) ba591f12 — attach the gate CONDITION (~150 bytes/family, four families) as a second Content block on the first refusal of each family, at the `call_tool_inner` assembly point where both Ok and Err converge. Deliberately NOT the 9.9 KB guide body: the operator chose the predicate over the guide when offered three options.
**Prediction:** Falsifiable, measured against the § Baselines row of `docs/trackers/2026-08-16-iron-law-gate-firing-audit.md` over a comparable single-project window after these commits. (1) PER-SESSION repeat falls materially — il1 from 71% and il3_pipe from 47%, toward the il4/il5 control of 0%. (2) Immediate repeat stays at ~3% — it was already near-ceiling and has nothing to gain; a change there would indicate a confound, not an effect. (3) Absolute il3_pipe volume drops ~24% and il3_shell_on_source ~39% from the gate relaxations alone, independent of any teaching effect — so the two must be separated when reading the re-measurement, or the relaxation will be misread as the predicate working.
**Confidence:** Medium. The DEFICIT is strong field evidence (n=557 refusals, 24-47 sessions per family, one month, single project, and a within-corpus control at 0%). The INTERVENTION is n=0: no session has yet run under it, and prediction (1) is exactly the kind of near-threshold claim my own `pre-register-model-and-n-near-threshold` memory says not to call on small samples. Lowered from high by one further consideration: per-session repeat is grouped by `session_id`, so an /mcp reconnect splits one conversation in two and biases the baseline DOWNWARD — the 71% and 47% are conservative, which helps the deficit claim and muddies the delta.

## A-24 — Iron-Law refusals teach the call, not the predicate: 96% immediate compliance but 47-71% per-session repeat, and the guide holding the predicate cannot arrive on an Err

**Gap, and two independent halves measured in one pass.** Iron-Law violations are 62% of all errors
(557/894), and the refusal message is the only surface reaching an agent at the moment of the
mistake — it names WHAT was blocked and never WHY the predicate fired. The two figures separate the
halves: immediate compliance 96% and immediate repeat 3% (this guard is healthy), against
**per-session repeat of 47% for `il3_pipe` and 71% for `il1`** — so agents obey every time and
cannot predict the next one. `iron-laws-detail`, which holds the predicate, was fetched **once in 30
days** against those 557 violations, and could not have arrived anyway: guide injection sits after
`self.call(..)?` in `call_content`, so an `Err` never reaches it. Second half: the gate was also
over-firing — 47 of 94 `git` refusals carried an explicit output limiter, and 43 of 111
`shell_on_source` refusals were `wc` (a count, not content) or a path outside the project where the
suggested `symbols` remedy cannot serve at all.
