---
kind: entry
status: recorded
title: 'T-26: grepping transcripts for friction is a wrong-tool choice with a measured false-positive rate'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-26
**Tool:** grep
**Verdict:** wrong-tool
**Session:** 851504c5 + 5 dispatched POV agents
**Summary:** Four attempts to measure agent friction from Claude Code transcript text, each on a different signal, each returning a plausible number and no error — which is why nothing raised. (1) Keyword search for user corrections ('no,', 'wait', "don't", "that's wrong") over 154 user-role entries: 67 hits, 0 genuine — every one a synthetic wrapper (skill preambles, task-notification blocks, <local-command-caveat>, compaction summaries); after an exclusion list, 3 genuine corrections across 4 large sessions. (2) Text-grep 'This call is blocked' to count hook denials: ~4x overcount (13 raw hits vs 3 real denials in one file), because the phrase also appears in prose discussing denials, including subagent reports about this very investigation. (3) is_error as a friction flag: dismissed as useless (1 hit in 683 entries) — wrongly, since it is absent on codescout RecoverableErrors by design and present on 153/153 hook denials; two mechanisms, two records, one grep sees neither cleanly. (4) thinking blocks as the substrate for logic-friction detection: 0 of 4,906 carry text — Opus-5/Sonnet-5 emit an encrypted signature only, so ~10M reasoning tokens were generated and discarded. The structured fields were there the whole time: usage.db's err_family (26 families, backfilled, fingerprint-versioned) and Claude Code's own toolDenialKind both predate every grep written, and both were reached only after a grep had produced a number. Corollary that cost real work: the phrase families an agent guesses are the weak ones — over 4,180 narration blocks, 'actually' fired 337 times at ~25% precision and 'wait' once, while first-person error admissions ('I was wrong', 'I blurred', 'misread') fired 12 times at 100% precision and self-correction verbs 39 times at 100% on the sampled subset. Instruments filed as bugs: cc-py cost double-counting split assistant entries (2.1-2.6x inflation), friction-target omitting command and file path (52.5% of errors unattributable), telemetry session-id frozen while the ledger re-keys per call (30.9% of rows mis-attributed).
**Prompt gap:** General: when the question is about tool-call behaviour, the structured telemetry is the instrument and the transcript is the corroborator — not the reverse. No prompt surface says so, and analyze-usage's nine canonical queries contain no error-taxonomy query keyed on err_family, so an agent asked to 'measure frictions' has no obvious structured entry point. codescout-specific: the RecoverableError -> isError:false convention is documented as an error-handling decision and nowhere as a measurement consequence, so an analyst reading transcripts cannot know that codescout's largest error population is invisible to the protocol flag — one line in get_guide('error-handling') would close it.

### T-26 — grepping transcripts for friction is a wrong-tool choice with a measured false-positive rate

**Tool:** `grep` (on transcript JSONL) vs structured telemetry · **Verdict:** wrong-tool · **Session:** `851504c5` + 5 dispatched POV agents

Four attempts to measure agent friction from Claude Code transcript text, each on a
different signal, each returning a plausible number and no error — which is why nothing
raised:

| Attempt | Result |
|---|---|
| Keyword search for user corrections (`no,`, `wait`, `don't`, `that's wrong`) over 154 user-role entries | **67 hits, 0 genuine.** Every one a synthetic wrapper: skill preambles (`Base directory for this skill:`), task-notification blocks, `<local-command-caveat>`, compaction summaries. After an exclusion list: **3** genuine corrections across 4 large sessions |
| Text-grep `This call is blocked` to count hook denials | **~4x overcount** (13 raw hits vs 3 real denials in one file) — the phrase also appears in prose *discussing* denials, including subagent reports about this very investigation |
| `is_error` as a friction flag | Dismissed as useless (1 hit in 683 entries) — **wrongly.** It is absent on codescout `RecoverableError`s *by design* (`RecoverableError -> isError:false`) and present on **153/153** hook denials. Two mechanisms, two records; one grep sees neither cleanly |
| `thinking` blocks as the substrate for logic-friction detection | **0 of 4,906 carry text.** Opus-5/Sonnet-5 emit an encrypted `signature` only; just `claude-sonnet-4-6` emits plaintext. ~10M reasoning tokens generated and discarded |

**The structured fields were there the whole time.** `usage.db`'s `err_family` (26 families,
backfilled, fingerprint-versioned) and Claude Code's own `toolDenialKind` (present on every
denial, `permission-rule` vs `user-rejected`) both predate every grep written above, and
both were reached only *after* a grep had already produced a number.

**Corollary that cost real work: the phrase families an agent guesses are the weak ones.**
Measured over 4,180 narration blocks — `actually` fired **337** times at ~25% precision;
`wait` fired **once**; while first-person error admissions (`I was wrong`, `I blurred`,
`misread`) fired **12** times at **100%** precision, and self-correction verbs (`corrects
my`, `contradicts what I`) **39** times at **100%** on the sampled subset.

**Prompt gaps.** *General:* when the question is about tool-call behaviour, the structured
telemetry is the instrument and the transcript is the corroborator — not the reverse. No
prompt surface says so, and `analyze-usage`'s nine canonical queries contain no
error-taxonomy query keyed on `err_family`, so an agent asked to "measure frictions" has no
obvious structured entry point. *codescout-specific:* the `RecoverableError -> isError:false`
convention is documented as an **error-handling** decision and nowhere as a **measurement**
consequence — an analyst reading transcripts cannot know that codescout's largest error
population is invisible to the protocol flag. One line in `get_guide("error-handling")`
would close it.

**Instruments filed as bugs:**
`docs/issues/archive/2026-08-20-cc-py-cost-double-counts-split-assistant-entries.md`
(2.1-2.6x cost
inflation),
`docs/issues/archive/2026-08-20-friction-target-omits-command-and-file-path.md` (**52.5%**
of errors unattributable — the "38%" first recorded here was relayed without recomputation;
the alias half is fixed and archived in `db76f69a`, the `command` half is target-less by
decision),
`docs/issues/archive/2026-08-20-telemetry-session-id-frozen-while-the-ledger-re-keys-per-call.md`
(30.9% of rows mis-attributed).
