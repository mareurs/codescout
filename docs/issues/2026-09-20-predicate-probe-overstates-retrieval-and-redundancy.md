---
id: a8f384cc0052d7b9
kind: bug
status: mitigated
title: 'BUG: predicate probe counts next-call buffer syntax and repeated arguments as retrieval and redundancy'
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
opened: 2026-09-20
closed: 2026-10-17
owner: marius
severity: medium
unverified: 'q2''s redundancy figure is still an upper bound (run_command, doc and rename writes and a differently spelled path are invisible; no source-state evidence is collected), and the legacy key names still overclaim by name, kept on purpose for comparability with the recorded 32.1%. The retrieval-horizon question is SETTLED: the user chose the next call on 2026-10-17 (a84f492d).'
---

# BUG: predicate probe observations are broader in prose than in the instrument

## Summary

The observer-phase research and overflow handoff promote next-call reference syntax into eventual retrieval of a particular overflow, and identical read arguments into redundant reads. The implementation observes neither eventual target retrieval nor unchanged source content.

**Re-verified 2026-09-25 (medium-tier sweep, `experiments` @ `fcd451de`) — partial.** The prose overclaim is
fixed at `5909c464` (patch-id `2f48235a28b166c55646cd51ad9befee1ebdb72f`); the INSTRUMENT defect is still live.
The probe, loaded via importlib and fed synthetic rows, reproduces all three counterexamples: q4 returns
`{'switched_tool': 1}` although the overflow's own buffer is read two calls later; `classify_next` returns
`queried_the_buffer` for an unrelated `@cmd_` handle; q2 counts `repeat_with_identical_args=1` for read → edit →
same read. Its logic is unchanged since `04734cdc`. **New since filing:** `a832ae89` added `emitted_output_id` /
`read_output_ids` columns (370 / 441 rows now) that the probe does not use — they record a handle MENTIONED, not
content delivered, so matching on them needs that label. The research doc's `classify_next` citation
(`:301-316`) has drifted to `:307-334`.

## Symptom (Effect)

The research Q4 correctly labels its table as next-call classification, but its implication and the handoff describe results as never retrieved. Q2 calls identical-argument reads unambiguously redundant. These conclusions exceed the predicates and could select the wrong intervention.

## Reproduction

At HEAD `934126f8`, import `docs/boxes/quality/probes/files/2026-11-26-which-usage-db-base-rates-repeat-reads-and-zero-match-greps/probe-predicate-candidates.py` with importlib and call its functions with synthetic rows. Each row supplies session_id, called_at, tool, input_json and overflowed.

1. Overflowing read, then grep, then read of its buffer: q4 reports `switched_tool`, even though the later read is present.
2. Overflowing read, then read of an unrelated buffer: classify_next reports `queried_the_buffer`.
3. Read a path, edit the same path, repeat the read arguments: q2 reports one `repeat_with_identical_args`.

Observed in a direct Python execution on 2026-09-20; exit code 0. These are counterexamples to the interpretation, not a remeasurement of the historical corpus.

## Environment

Shared codescout checkout, HEAD `934126f8`; direct calls to the committed Python probe. No usage payloads copied or exported.

## Root cause

q4 examines only seq[i + 1]. classify_next looks for any REF_PREFIXES string in the next input and never reads the originating response to match its handle. q2 retains normalized argument identity by session/path without checking intervening edits or content versions. Argument equality does not imply result equality.

## Evidence

- `docs/boxes/quality/probes/files/2026-11-26-which-usage-db-base-rates-repeat-reads-and-zero-match-greps/probe-predicate-candidates.py`: q4, classify_next, q2, opened through symbols and exercised directly.
- `docs/research/2026-09-20-predicate-candidates-for-the-observer-phase.md`: Q2, Q4 and implications.
- `docs/trackers/archive/2026-09-20-handoff-overflow-retrieval-discriminator-2026-11-24.md`: measured versus unmeasured section.

## Hypotheses tried

The instrument might track a result's exact handle across subsequent calls. Rejected by the function bodies and the delayed/unrelated-buffer counterexamples.

Repeated arguments might by construction mean redundant reads. Rejected by the read/edit/read counterexample; historical content equality remains unmeasured.

## Fix

Not implemented. First narrow the prose to the literal observables: next recorded call contains buffer-reference syntax; read arguments repeat within a session. Any claim about eventual retrieval requires matching the originating handle over a declared observation horizon. Any redundancy verdict requires source-state/principal evidence. Whether unread content was needed remains a separate outcome question even after correcting linkage.

## Tests added

No persistent tests. Three direct synthetic probes observed the behaviors above.

## Workarounds

Use these figures for case discovery only. Do not report 32.1% as an eventual retrieval rate or its complement as never retrieved. Do not automatically suppress repeated reads.

## Resume

Reconcile the research/handoff wording with the instrument before selecting a predicate or intervention. No implementation or historical rerun was performed in this session.

**2026-09-21 — prose narrowed to the literal observables; the instrument is UNCHANGED and this defect is live.** Four surfaces reconciled, in the same commit as this note:

- `docs/trackers/archive/2026-09-20-handoff-overflow-retrieval-discriminator-2026-11-24.md` (`d3d27907e6e48db2`) — retitled off "unretrieved"; the question and the measured/not-measured sections now state the next-call classification and both linkage defects; the linkage repair is named as part of the handed-off work rather than as a precondition someone already met.
- `docs/research/2026-09-20-predicate-candidates-for-the-observer-phase.md` (`555135b94c321741`) — Q2's "the same bytes fetched twice", Q4's "moved on without retrieving it", and both implication bullets. **The Q4 table's labels were already correct and were left untouched.** That is the lesson worth keeping: the instrument and its immediate labelling were honest, and the promotion into an eventual-retrieval rate happened in prose one section downstream.
- `docs/boxes/quality/probes/files/2026-11-26-which-usage-db-base-rates-repeat-reads-and-zero-match-greps/probe-predicate-candidates.py` — `(redundant)` removed from `q2`'s docstring; `classify_next` given a docstring naming its horizon and linkage limits. Comment-only, no logic touched, `py_compile` clean, so the committed figures stay reproducible.
- `docs/PROBES.md` (`fe0cdbd8eecdebd9`) — the Q4 blind spot was absent from the column whose entire purpose is blind spots.

Deliberately NOT done, and the reason this stays open rather than archived: `classify_next` still cannot match a handle to its origin, so **no eventual-retrieval figure exists**. Producing one needs handle matching over a **declared observation horizon** — chosen and stated, since "the next call" is itself a horizon and is the one that produced the overclaim. A redundancy verdict likewise still needs source-state evidence `q2` does not collect. And whether unread content was *needed* remains a separate outcome question even after the linkage is repaired.

No figure was recomputed and no historical rerun was performed, so the magnitudes of both errors remain unmeasured; 32.1% was left in place throughout as a correct measurement of a narrower thing.

## Update 2026-10-16 — handle-matched fields added

Added to `docs/boxes/quality/probes/files/2026-11-26-which-usage-db-base-rates-repeat-reads-and-zero-match-greps/probe-predicate-candidates.py`, **additively** (every existing key is byte-identical
old versus new on one usage.db snapshot; verified by diffing the two `--json` outputs with the new keys
stripped):

- `q4.own_handle_referenced_later` matches the handle each overflow emitted (`emitted_output_id`)
  against the handles later calls in the same `session_id` recorded as referenced (`read_output_ids`),
  at horizons 1, 3, 10 calls and session end, side by side. It also reports
  `overflowed_calls_without_handle` (unlinkable, excluded from every denominator) and
  `next_call_queried_other_buffer` (the size of `classify_next`'s overcount).
- `q2.repeat_with_identical_args_no_named_edit_between` drops re-reads that follow an
  `edit_file`/`edit_code`/`create_file` naming the same path string. Still an upper bound.
- An older db without the two columns degrades to "unlinkable" instead of failing.

Measured on a copy of the live db (63,211 rows): 4,248 overflows, 600 unlinkable; of 3,652 linkable,
own handle referenced at the next call 808 (22.12%), within 3 calls 1,135 (31.08%), within 10 1,400
(38.34%), by session end 1,528 (41.84%). `classify_next`'s `queried_the_buffer` was 25.47% of all
overflows, 175 of them an unrelated buffer. q2: 223 identical-args repeats (3.19% of 6,998 path
reads), 202 (2.89%) with no named edit between.

Tests: `tests/test_probe_predicate_candidates.py` (14 cases, all failing against the old script:
the three counterexamples above plus unlinkable overflow, cross-session handle, malformed
`read_output_ids`, malformed edit input, empty input, missing columns).

The `docs/PROBES.md` Q4/Q2 cells and the `classify_next` docstring now state the measured over- and
undercount, the 600 unlinkable overflows and the new keys.

## Resolution

Status `mitigated` (set 2026-10-16, on the coordinator's instruction): additive instrumentation landed
(`own_handle_referenced_later`, `repeat_with_identical_args_no_named_edit_between`, 14 regression tests,
`classify_next` and `docs/PROBES.md` Q4/Q2 cells now name the measured over- and undercount, the 600
unlinkable overflows and the new keys). The existing keys keep their names and meaning.

**Decided 2026-10-17, by the user: the headline eventual-retrieval figure is the NEXT CALL (horizon 1).**
Landed at `a84f492d` (patch-id `3e06f5f539338c4cba7dc47190b00adc85b2722e`, on `experiments`' line, not yet
on `master`): `q4.own_handle_referenced_later.headline` names the horizon (`horizon_calls: 1`) and carries
its value, what it measures (`own handle referenced at the next call`) and its limit (`a mention in
read_output_ids, not proof the content was needed`); the human-readable report prints it first. The
1 / 3 / 10 / session-end figures stay beside it, unchanged. Six regression tests (five red before the
change; mutating `HEADLINE_HORIZON` to 3 reds two of them). Measured on a COPY of the live db taken
2026-10-17 (the live file was not read in place): 817 of 3,808 linkable overflows, 21.45%. That is a later
snapshot than the 2026-10-16 one above (808 of 3,652, 22.12%), a different population, so the two are not a
trend.

**Key names deliberately kept.** `classify_next`'s `queried_the_buffer`, `next_call_pct` and the rest keep
their names and meaning, so the recorded 32.1% stays reproducible; the name overclaim is carried by the
docstrings and `docs/PROBES.md`, not by a rename. Additivity was checked at the bytes: the old script and the
new one were run with `--json` on the same db copy, and with `headline` stripped from the new output the two
are byte-identical (`diff` empty).

**What this does NOT close.** The redundancy half: `q2`'s no-named-edit-between figure is still an upper
bound (writes by `run_command`, `doc` or rename, and a differently spelled path, are invisible), and no
source-state evidence is collected, so status stays `mitigated` and the `unverified:` caveat is reworded to
say so rather than cleared. "Referenced" is still a mention, so whether unread content was *needed* is
separate and unmeasured.

## References

- `docs/research/2026-09-20-predicate-candidates-for-the-observer-phase.md`
- `docs/trackers/archive/2026-09-20-handoff-overflow-retrieval-discriminator-2026-11-24.md`
